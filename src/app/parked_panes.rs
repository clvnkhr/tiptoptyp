use std::hash::{DefaultHasher, Hash, Hasher};

use super::*;
use crate::editor_data::SourceMetrics;

type CursorCoordinates = Option<(usize, usize)>;

#[derive(Clone, Copy)]
pub(super) struct SourceStatus {
    document: DocumentKey,
    cursor_index: Option<usize>,
    metrics: SourceMetrics,
    coordinates: CursorCoordinates,
}

impl EditorApp {
    pub(super) fn allows_parked_pane(&self, context: &egui::Context) -> bool {
        self.background_activity.is_parked()
            && self.snapshot_scene.is_none()
            && !self.captures.has_pending()
            && !self.process_close_pending()
            && self.app_popup.is_none()
            && context.input(|input| {
                !input.focused
                    && !input.viewport().close_requested()
                    && input.raw.hovered_files.is_empty()
                    && input.raw.dropped_files.is_empty()
                    && input.raw.events.iter().all(|event| {
                        matches!(
                            event,
                            egui::Event::PointerMoved(_)
                                | egui::Event::MouseMoved(_)
                                | egui::Event::PointerGone
                                | egui::Event::WindowFocused(false)
                        )
                    })
            })
    }

    pub(super) fn parked_presentation_revision(&self) -> u64 {
        self.parked_presentation_revision
    }

    pub(super) fn invalidate_parked_panes(&mut self) {
        self.parked_presentation_revision = self.parked_presentation_revision.wrapping_add(1);
    }

    pub(super) fn reset_parked_panes(&mut self) {
        self.reset_parked_source();
        self.parked_explorer.reset();
        self.reset_parked_terminal();
    }

    pub(super) fn reset_parked_source(&mut self) {
        self.parked_source.reset();
        self.parked_source_status = None;
    }

    pub(super) fn source_status(
        &mut self,
        context: &egui::Context,
    ) -> (SourceMetrics, CursorCoordinates) {
        let cursor_index = self.source_cursor_index(context);
        if let Some(status) = self.parked_source_status
            && status.document == self.document().key()
            && status.cursor_index == cursor_index
        {
            return (status.metrics, status.coordinates);
        }
        self.prepare_editor_source_data();
        (
            self.editor_data.source_metrics(),
            cursor_index.map(|index| self.editor_data.line_column_at_char(index)),
        )
    }

    fn parked_document_presentation(&self) -> DefaultHasher {
        let mut key = DefaultHasher::new();
        self.parked_presentation_revision.hash(&mut key);
        let (_, diagnostics, visibility) = self.diagnostic_presentation();
        (diagnostics, visibility).hash(&mut key);
        self.preview.content.artifact_key().hash(&mut key);
        for change in self.git_editor.hunks.iter().flat_map(|hunk| &hunk.changes) {
            change.lines.hash(&mut key);
            std::mem::discriminant(&change.kind).hash(&mut key);
            change.old_line_count.hash(&mut key);
            change.new_line_count.hash(&mut key);
        }
        key
    }

    pub(super) fn release_parked_source_rendering(&mut self, context: &egui::Context) {
        self.compact_parked_source_scroll(context);
        // The status bar needs only the source counts and caret position
        // while the text widget is frozen. Release the per-scalar index too.
        let (metrics, coordinates) = self.source_status(context);
        self.parked_source_status = Some(SourceStatus {
            document: self.document().key(),
            cursor_index: self.source_cursor_index(context),
            metrics,
            coordinates,
        });
        self.clear_source_document_caches();
        tex_inline_hints::clear_viewport_cache(context);
    }

    pub(super) fn show_source_or_snapshot(&mut self, ui: &mut egui::Ui) {
        let available = self.allows_parked_pane(ui.ctx())
            && !self.source_edit_blocked()
            && self.document_diff.is_none()
            && self.pending_editor_selection.is_none()
            && self.editor_completion.is_none()
            && self.snippet_session.is_none()
            && !self.find_bar.visible
            && self.overleaf_presence_for_active().is_empty();
        let document = self.document().key();
        let key = available
            .then(|| {
                let mut presentation = self.parked_document_presentation();
                self.git_editor
                    .has_gutter(self.document().path().as_deref())
                    .hash(&mut presentation);
                parked_surface::Key::new(ui, document, presentation.finish())
            })
            .flatten();

        if let Some(key) = key {
            if self.parked_source.paint(ui, key) {
                retain_parked_keyboard_focus(ui, source_editor_id(ui.ctx()));
                if self.parked_source.take_admitted() {
                    self.release_parked_source_rendering(ui.ctx());
                    ui.fonts_mut(|fonts| fonts.clear_layout_cache());
                }
                return;
            }
            self.show_editor(ui);
            // An effect during the live pass may have replaced the source or
            // selected another presentation. Its new frame owns its own key.
            if document == self.document().key() {
                self.parked_source.capture(ui, key);
            }
        } else {
            self.reset_parked_source();
            self.show_editor(ui);
        }
    }

    pub(super) fn show_workspace_or_snapshot(&mut self, ui: &mut egui::Ui) -> Option<f32> {
        let available = self.allows_parked_pane(ui.ctx())
            && self.workspace.is_some()
            && self.explorer.focused_section().is_none()
            && self.explorer.active_search().is_none()
            && self.overleaf_explorer().is_none()
            && self.overleaf_workspace_label().is_none()
            && !self.git.operation_busy();
        let document = self.document().key();
        let key = available
            .then(|| {
                let mut presentation = self.parked_document_presentation();
                self.tabs.has_unsaved_changes().hash(&mut presentation);
                self.designated_preview_path().hash(&mut presentation);
                parked_surface::Key::new(ui, document, presentation.finish())
            })
            .flatten();

        if let Some(key) = key {
            if self.parked_explorer.paint(ui, key) {
                return None;
            }
            let comparison_bottom = self.show_workspace(ui);
            if document == self.document().key() {
                self.parked_explorer.capture(ui, key);
            }
            comparison_bottom
        } else {
            self.parked_explorer.reset();
            self.show_workspace(ui)
        }
    }
}

/// egui retires keyboard focus when its widget ID is absent from a pass.
/// Keep the existing focus registered without accepting events in the image.
pub(super) fn retain_parked_keyboard_focus(ui: &egui::Ui, id: egui::Id) {
    if ui.memory(|memory| memory.has_focus(id)) {
        ui.interact(
            ui.max_rect().intersect(ui.clip_rect()),
            id,
            Sense::focusable_noninteractive(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parked_presentation_can_be_discarded_without_the_local_session() {
        let workspace = tempfile::tempdir().unwrap();
        let path = workspace.path().join("offline.tex");
        let source = "Local source.";
        fs::write(&path, source).unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, workspace.path().into());
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            path.clone(),
            DocumentKind::Tex,
            Some(fingerprint(source.as_bytes())),
        );
        let cursor = CCursorRange::two(CCursor::new(2), CCursor::new(6));
        app.document_mut()
            .edit(cursor, |buffer| buffer.push_str(" Unsaved edit."));
        app.store_editor_cursor(&context, cursor);
        let live_status = app.source_status(&context);
        let key = app.document().key();

        app.release_parked_source_rendering(&context);
        assert!(app.editor_data.source_snapshot().is_empty());
        assert_eq!(app.source_status(&context), live_status);
        assert!(app.editor_data.source_snapshot().is_empty());
        app.reset_parked_panes();
        assert_eq!(app.source_status(&context), live_status);
        assert!(!app.editor_data.source_snapshot().is_empty());

        assert_eq!(app.document().key(), key);
        assert_eq!(app.document().path().as_ref(), Some(&path));
        assert_eq!(app.document().source(), "Local source. Unsaved edit.");
        assert!(app.document().is_dirty());
        assert_eq!(app.editor_snapshot(&context).cursor, cursor);
        assert_eq!(fs::read_to_string(path).unwrap(), source);
        assert!(app.document_mut().history_step(false, cursor).is_some());
        assert_eq!(app.document().source(), source);
    }

    #[test]
    fn input_requires_live_controls_even_before_focus_delivery() {
        let workspace = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, workspace.path().into());
        app.snapshot_scene = None;
        app.background_activity = BackgroundActivity::Parked;
        for events in [
            vec![egui::Event::PointerMoved(egui::pos2(20.0, 30.0))],
            vec![egui::Event::Text("First input".into())],
        ] {
            let passive = matches!(events[0], egui::Event::PointerMoved(_));
            context
                .run_ui(
                    egui::RawInput {
                        focused: false,
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        assert_eq!(app.allows_parked_pane(ui.ctx()), passive);
                    },
                )
                .drop_without_applying_deltas();
        }
    }
}
