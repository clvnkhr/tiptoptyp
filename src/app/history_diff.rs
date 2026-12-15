//! Read-only comparisons between retained undo checkpoints.
use super::*;
use crate::git::editor::{document_diff::DocumentDiff, full_view};
use tiptoptyp_core::editor_history::HistoryEntry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Selection {
    key: DocumentKey,
    entries: [HistoryEntry; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Earlier,
    Later,
    Both,
}

impl Side {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Earlier => "− Earlier",
            Self::Later => "+ Later",
            Self::Both => "± Earlier and later",
        }
    }

    pub(super) fn color(self, palette: theme::Palette) -> Color32 {
        match self {
            Self::Earlier => palette.error,
            Self::Later => palette.success,
            Self::Both => palette.accent,
        }
    }
}

impl Selection {
    // Tree rows move when branches are compressed. Only the retained
    // sequence in the review's own document revision identifies an endpoint.
    pub(super) fn side(self, key: DocumentKey, entry: HistoryEntry) -> Option<Side> {
        if self.key != key {
            return None;
        }
        match self
            .entries
            .map(|selected| selected.sequence == entry.sequence)
        {
            [true, true] => Some(Side::Both),
            [true, false] => Some(Side::Earlier),
            [false, true] => Some(Side::Later),
            [false, false] => None,
        }
    }

    pub(super) fn initial(
        key: DocumentKey,
        entries: &[HistoryEntry],
        current: HistoryEntry,
        clicked: HistoryEntry,
    ) -> Option<Self> {
        let other = if clicked.current {
            clicked
                .parent
                .and_then(|index| entries.get(index))
                .or_else(|| {
                    entries
                        .iter()
                        .rev()
                        .find(|entry| entry.parent == Some(clicked.index))
                })
                .copied()?
        } else {
            current
        };
        Some(Self::new(key, [clicked, other]))
    }

    fn new(key: DocumentKey, mut entries: [HistoryEntry; 2]) -> Self {
        entries.sort_unstable_by_key(|entry| entry.sequence);
        Self { key, entries }
    }
}

enum Comparison {
    Computing(LatestJob<DocumentDiff>),
    Ready(DocumentDiff),
    Failed,
}

pub(super) struct Review {
    selection: Selection,
    path: PathBuf,
    comparison: Comparison,
    reset_scroll: bool,
}

impl Review {
    pub(super) fn selection(&self) -> Selection {
        self.selection
    }

    fn loading(&self) -> bool {
        matches!(self.comparison, Comparison::Computing(_))
    }

    fn poll(&mut self) -> Result<(), String> {
        let Comparison::Computing(job) = &mut self.comparison else {
            return Ok(());
        };
        match job.poll() {
            LatestJobPoll::Ready(diff) => self.comparison = Comparison::Ready(diff),
            LatestJobPoll::Failed(error) => {
                self.comparison = Comparison::Failed;
                return Err(error);
            }
            LatestJobPoll::Pending => {}
            LatestJobPoll::Idle => unreachable!("computing comparison must own an active job"),
        }
        Ok(())
    }

    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn inspect(&self) -> serde_json::Value {
        match &self.comparison {
            Comparison::Ready(diff) => serde_json::json!({
                "earlier": crate::desktop_test::fingerprint(&diff.before),
                "later": crate::desktop_test::fingerprint(&diff.current),
            }),
            _ => serde_json::Value::Null,
        }
    }
}

impl EditorApp {
    pub(super) fn compare_undo_versions(&mut self, context: &egui::Context) {
        let document = self.document();
        let Some(current) = document.current_history_entry() else {
            self.report_action(NoticeKind::Info, "No undo versions to compare");
            return;
        };
        let entries: Vec<_> = document.history_entries().collect();
        if let Some(selection) = Selection::initial(document.key(), &entries, current, current) {
            self.open_history_diff(context, selection);
        } else {
            self.report_action(NoticeKind::Info, "No undo versions to compare");
        }
    }

    pub(super) fn open_history_diff(&mut self, context: &egui::Context, selection: Selection) {
        if self.history_diff.as_ref().is_some_and(Review::loading)
            || (self.history_diff.is_none() && self.source_edit_blocked())
        {
            return;
        }
        let document = self.document();
        let [first, second] = selection
            .entries
            .map(|entry| document.history_source(selection.key, entry.sequence));
        let (Some(first), Some(second)) = (first, second) else {
            return;
        };
        let path = document.path().clone().unwrap_or_else(|| {
            let extension = document
                .kind()
                .typesetting_language()
                .map_or("txt", |language| language.extension());
            PathBuf::from("untitled").with_extension(extension)
        });
        let mut job = LatestJob::default();
        if let Err(error) = job.start_and_repaint("Compare undo versions", context, move || {
            Ok(DocumentDiff::new(
                first.materialize().to_string(),
                &second.materialize(),
            ))
        }) {
            self.report_action(NoticeKind::Error, error);
            return;
        }
        self.history_diff = Some(Review {
            selection,
            path,
            comparison: Comparison::Computing(job),
            reset_scroll: true,
        });
        if !self.view_mode.shows_code() {
            self.view_mode = ViewMode::Split;
        }
        let editor = source_editor_id(context);
        context.memory_mut(|memory| memory.surrender_focus(editor));
        self.editor_completion = None;
        self.clear_editor_hover();
        self.close_app_popup();
        self.report_action(NoticeKind::Info, "Opened Undo History Diff");
        context.request_repaint();
    }

    pub(super) fn close_history_diff(&mut self, context: &egui::Context) {
        if self.history_diff.take().is_some() {
            // The Close button can run after the pane has painted. Publish
            // focus only when the source widget is part of the accessibility tree.
            let id = return_focus_id(context);
            context.data_mut(|data| data.insert_temp(id, Some(self.document().key())));
            context.request_repaint();
        }
    }

    pub(super) fn restore_history_diff_focus(&mut self, context: &egui::Context) {
        let id = return_focus_id(context);
        if context.data_mut(|data| data.remove_temp::<Option<DocumentKey>>(id).flatten())
            == Some(self.document().key())
        {
            self.focus_source_editor(context);
        }
    }

    /// Returns true while this comparison owns the source pane.
    pub(super) fn show_history_diff_panel(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(mut review) = self.history_diff.take() else {
            return false;
        };
        if review.selection.key != self.document().key() {
            return false;
        }
        if let Err(error) = review.poll() {
            self.report_action(NoticeKind::Error, error);
        }
        let bounds = ui.available_rect_before_wrap();
        let action = ui
            .scope_builder(egui::UiBuilder::new().max_rect(bounds), |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(bounds));
                show(ui, &mut review, self.document(), &self.settings)
            })
            .inner;
        ui.allocate_rect(bounds, Sense::hover());
        self.history_diff = Some(review);
        match action {
            Some(Action::Close) => self.close_history_diff(ui.ctx()),
            Some(Action::Compare(selection)) => self.open_history_diff(ui.ctx(), selection),
            None => {}
        }
        true
    }
}

fn return_focus_id(context: &egui::Context) -> egui::Id {
    source_editor_id(context).with("undo-history-return-focus")
}

enum Action {
    Close,
    Compare(Selection),
}

fn label(entry: HistoryEntry) -> String {
    if entry.parent.is_none() {
        return "Initial version".to_owned();
    }
    if let Some(time) = entry.timestamp {
        format!(
            "{} · Edit {}",
            version_history::timestamp(time),
            entry.sequence
        )
    } else {
        format!("Edit {}", entry.sequence)
    }
}

fn show(
    ui: &mut egui::Ui,
    review: &mut Review,
    document: &DocumentSession,
    settings: &AppSettings,
) -> Option<Action> {
    theme::apply_compact_tool_spacing(ui);
    let mut action = None;
    ui.horizontal(|ui| {
        ui.strong("Undo History Diff");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let close = ui.button("Close");
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::observe("history_diff.close", &close);
            if close.clicked() {
                action = Some(Action::Close);
            }
        });
    });
    ui.add_enabled_ui(!review.loading(), |ui| {
        ui.columns(2, |columns| {
            for (side, ui) in columns.iter_mut().enumerate() {
                let role = [Side::Earlier, Side::Later][side];
                let title = ui.colored_label(role.color(theme::palette(ui.ctx())), role.title());
                let selected = review.selection.entries[side];
                let id = ui.make_persistent_id(("undo-version", side));
                let selector = egui::ComboBox::from_id_salt(id)
                    .selected_text(label(selected))
                    .wrap_mode(egui::TextWrapMode::Truncate)
                    .width((ui.available_width() - theme::SPACE.small).max(1.0))
                    .show_ui(ui, |ui| {
                        for entry in document.history_entries() {
                            if ui
                                .selectable_label(entry == selected, label(entry))
                                .clicked()
                            {
                                let mut entries = review.selection.entries;
                                entries[side] = entry;
                                if entry != selected {
                                    action = Some(Action::Compare(Selection::new(
                                        review.selection.key,
                                        entries,
                                    )));
                                }
                            }
                        }
                    });
                selector.response.labelled_by(title.id);
            }
        });
    });
    ui.separator();
    match &review.comparison {
        Comparison::Computing(_) => {
            ui.label("Comparing versions…");
        }
        Comparison::Ready(diff) if diff.hunks.is_empty() => {
            ui.label("No text differences");
        }
        Comparison::Ready(diff) => {
            let id = ui.make_persistent_id("undo-history-diff");
            if std::mem::take(&mut review.reset_scroll) {
                full_view::reset_comparison_scroll(ui, id);
            }
            full_view::show_styled_comparison(ui, diff, id, &review.path, settings);
        }
        Comparison::Failed => {
            ui.label("Comparison unavailable");
        }
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{
        Harness,
        kittest::{Queryable as _, by},
    };

    fn branch(app: &mut EditorApp) {
        let document = app.document_mut();
        document.replace_unprojected_untitled("shared");
        document.edit(Default::default(), |source| source.push_str(" older"));
        document.history_step(false, Default::default()).unwrap();
        document.edit(Default::default(), |source| source.push_str(" newer"));
    }

    #[test]
    fn tree_markers_follow_both_selectors_by_sequence_and_expire_with_the_document() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        branch(&mut app);
        let key = app.document().key();
        let entries: Vec<_> = app.document().history_entries().collect();
        let either = |a: usize, b: usize| Selection::new(key, [entries[a], entries[b]]);
        let siblings = either(2, 1);
        assert_eq!(siblings.side(key, entries[1]), Some(Side::Earlier));
        assert_eq!(siblings.side(key, entries[2]), Some(Side::Later));
        assert_eq!(siblings.side(key, entries[0]), None);
        assert_eq!(siblings.side(key.after_edit(), entries[2]), None);
        let moved = either(1, 0);
        assert_eq!(moved.side(key, entries[0]), Some(Side::Earlier));
        assert_eq!(moved.side(key, entries[1]), Some(Side::Later));
        assert_eq!(moved.side(key, entries[2]), None);
        assert_eq!(either(1, 1).side(key, entries[1]), Some(Side::Both));
    }

    #[test]
    fn comparing_sibling_edits_leaves_current_source_and_redo_preference_unchanged() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        branch(&mut app);
        let key = app.document().key();
        let entries: Vec<_> = app.document().history_entries().collect();
        let selection = Selection::initial(key, &entries, entries[2], entries[1]).unwrap();
        app.open_history_diff(&context, selection);
        assert!(app.source_edit_blocked());
        let mut review = app.history_diff.take().unwrap();
        let Comparison::Computing(job) = &mut review.comparison else {
            panic!("a comparison worker should be running");
        };
        job.wait_until_ready_for_test().unwrap();
        review.poll().unwrap();
        let Comparison::Ready(diff) = &review.comparison else {
            panic!("expected a completed comparison");
        };
        assert_eq!(diff.before, "shared older");
        assert_eq!(diff.current, "shared newer");
        assert_eq!(app.document().key(), key);
        assert_eq!(app.document().current_history_entry(), Some(entries[2]));
        app.history_diff = Some(review);
        app.close_history_diff(&context);
        assert!(!app.source_edit_blocked());
        let document = app.document_mut();
        document.history_step(false, Default::default()).unwrap();
        assert_eq!(
            &*document
                .history_step(true, Default::default())
                .unwrap()
                .source,
            "shared newer"
        );
        app.open_history_diff(&context, selection);
        assert!(
            app.history_diff.is_none(),
            "the earlier request key is stale"
        );
    }

    #[test]
    fn docked_comparison_has_a_close_button_and_no_editable_text() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        branch(&mut app);
        app.settings.git_diff_style = crate::settings::GitDiffStyle::SideBySide;
        app.compare_undo_versions(&context);
        let review = app.history_diff.as_mut().unwrap();
        let Comparison::Computing(job) = &mut review.comparison else {
            panic!("a comparison worker should be running");
        };
        job.wait_until_ready_for_test().unwrap();

        let mut fonts_ready = false;
        let mut harness = Harness::builder()
            .with_size(Vec2::new(720.0, 480.0))
            .build_ui_state(
                |ui, app| {
                    if !fonts_ready {
                        theme::configure_test_fonts(ui.ctx());
                        fonts_ready = true;
                        return;
                    }
                    app.show_editor(ui);
                },
                app,
            );
        harness.run();
        harness.get_by_label("Undo History Diff");
        harness.get_by_label("− Earlier");
        harness.get_by_label("+ Later");
        harness.get_by_label("Older version contents");
        harness.get_by_label("Newer version contents");
        assert_eq!(
            harness
                .query_all(by().role(egui::accesskit::Role::MultilineTextInput))
                .count(),
            0
        );
        harness.get_by_label("Close").click();
        harness.run();
        assert!(harness.state().history_diff.is_none());
        harness.run();
        assert!(
            harness
                .ctx
                .memory(|memory| memory.has_focus(source_editor_id(&harness.ctx)))
        );
        assert_eq!(harness.state().document().source(), "shared newer");
    }
}
