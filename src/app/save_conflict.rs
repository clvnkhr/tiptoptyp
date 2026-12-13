//! Review the versions from a guarded write before changing the editor or disk.
use super::*;
use crate::{
    git::editor::{document_diff::DocumentDiff, full_view},
    save_io::DiskSnapshot,
    worker::{ExclusiveJob, OperationSummary},
};
use std::sync::atomic::{AtomicU64, Ordering};
use tiptoptyp_core::workflow::SaveContinuationToken;

const SALT: &str = "tiptoptyp-modal-overlay";
static NEXT_DIALOG_ID: AtomicU64 = AtomicU64::new(0);

pub(crate) struct Dialog {
    id: u64,
    path: PathBuf,
    key: DocumentKey,
    expected: Option<u64>,
    continuation: Option<SaveContinuationToken>,
    phase: Phase,
}

impl std::fmt::Debug for Dialog {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SaveConflict")
            .field("path", &self.path)
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

enum Phase {
    Preparing(ExclusiveJob<Comparison>),
    Comparing(Box<Comparison>),
    CheckingDisk {
        comparison: Box<Comparison>,
        job: ExclusiveJob<DiskSnapshot>,
    },
    Failed(String),
}

struct Comparison {
    fingerprint: u64,
    diff: DocumentDiff,
    draft: String,
    manual_merge: bool,
    draft_changed: bool,
    view: View,
    error: Option<String>,
}

#[derive(PartialEq, Eq)]
enum View {
    Compare,
    Edit { focus: bool },
}

impl Comparison {
    fn new(base: &str, editor: &str, observed: DiskSnapshot) -> Result<Self, String> {
        let DiskSnapshot::Present { fingerprint, bytes } = observed else {
            return Err("The file was deleted on disk. Save again to recreate it.".into());
        };
        let disk = String::from_utf8(bytes)
            .map_err(|_| "The disk version is not UTF-8 and cannot be compared.".to_owned())?;
        let merged = crate::text_merge::reconcile(base, editor, &disk);
        let manual_merge = merged.is_none();
        Ok(Self {
            fingerprint,
            diff: DocumentDiff::new(disk, editor),
            draft: merged.unwrap_or_else(|| editor.to_owned()),
            manual_merge,
            draft_changed: false,
            view: View::Compare,
            error: None,
        })
    }

    fn can_save_merge(&self) -> bool {
        !self.manual_merge || self.draft_changed
    }
}

impl OperationSummary for Comparison {
    fn completion_summary(&self) -> String {
        "Disk comparison ready".into()
    }
}

impl OperationSummary for DiskSnapshot {
    fn completion_summary(&self) -> String {
        "Checked the disk version".into()
    }
}

enum Action {
    Cancel,
    KeepEditor,
    SaveMerge,
    VerifyDisk,
    TakeDisk,
    CompareNewerDisk(DiskSnapshot),
}

impl Dialog {
    fn poll(&mut self) -> Option<Action> {
        match &mut self.phase {
            Phase::Preparing(job) => match job.poll() {
                LatestJobPoll::Ready(comparison) => {
                    self.phase = Phase::Comparing(Box::new(comparison));
                    None
                }
                LatestJobPoll::Failed(message) => {
                    self.phase = Phase::Failed(message);
                    None
                }
                _ => None,
            },
            Phase::CheckingDisk { job, comparison } => match job.poll() {
                LatestJobPoll::Ready(snapshot)
                    if snapshot.fingerprint() == Some(comparison.fingerprint) =>
                {
                    Some(Action::TakeDisk)
                }
                LatestJobPoll::Ready(snapshot) => Some(Action::CompareNewerDisk(snapshot)),
                LatestJobPoll::Failed(error) => {
                    let Phase::CheckingDisk { mut comparison, .. } =
                        std::mem::replace(&mut self.phase, Phase::Failed(error.clone()))
                    else {
                        unreachable!()
                    };
                    comparison.error = Some(error);
                    self.phase = Phase::Comparing(comparison);
                    None
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn verify_disk(&mut self, context: &egui::Context) {
        let Phase::Comparing(mut comparison) =
            std::mem::replace(&mut self.phase, Phase::Failed("No disk comparison".into()))
        else {
            unreachable!("only a comparison can verify the disk")
        };
        let path = self.path.clone();
        let mut job = ExclusiveJob::default();
        match job.start_and_repaint("Check disk version", context, move || {
            DiskSnapshot::read(&path)
                .map_err(|error| format!("Could not read {}: {error}", path.display()))
        }) {
            Ok(()) => self.phase = Phase::CheckingDisk { comparison, job },
            Err(error) => {
                comparison.error = Some(error);
                self.phase = Phase::Comparing(comparison);
            }
        }
    }

    fn comparison(self) -> Option<Box<Comparison>> {
        match self.phase {
            Phase::Comparing(comparison) | Phase::CheckingDisk { comparison, .. } => {
                Some(comparison)
            }
            _ => None,
        }
    }
}

impl EditorApp {
    pub(super) fn disk_review_available(&self) -> bool {
        !self.tabs.is_empty()
            && self.document().kind().is_editable()
            && self.document().disk_fingerprint().is_some()
            && self
                .document()
                .path()
                .as_deref()
                .is_some_and(|path| !self.is_overleaf_path(path))
    }

    pub(super) fn review_changes_on_disk(&mut self, context: &egui::Context) {
        if self.disk_review_available()
            && !self.document_flow_busy()
            && let Some(path) = self.document().path().clone()
        {
            self.present_save_conflict(path, None, context);
        }
    }

    pub(super) fn present_save_conflict(
        &mut self,
        path: PathBuf,
        observed: Option<DiskSnapshot>,
        context: &egui::Context,
    ) {
        let document = self.document();
        let editor = match document.canonical_snapshot() {
            Ok(snapshot) => snapshot.source().to_owned(),
            Err(error) => {
                self.show_file_error(error.to_string());
                return;
            }
        };
        let base = document.saved_canonical_source().to_owned();
        let key = document.key();
        let expected = document.disk_fingerprint();
        let worker_path = path.clone();
        let mut job = ExclusiveJob::default();
        if let Err(error) = job.start_and_repaint("Compare disk changes", context, move || {
            let from_palette = observed.is_none();
            let observed = match observed {
                Some(observed) => observed,
                None => DiskSnapshot::read(&worker_path).map_err(|error| {
                    format!("Could not read {}: {error}", worker_path.display())
                })?,
            };
            if from_palette
                && observed.fingerprint().is_some()
                && observed.fingerprint() == expected
            {
                return Err("The file on disk matches the last saved version.".into());
            }
            Comparison::new(&base, &editor, observed)
        }) {
            self.show_file_error(error);
            return;
        }
        self.document_workflow
            .set_modal(AppModal::SaveConflict(Box::new(Dialog {
                id: NEXT_DIALOG_ID.fetch_add(1, Ordering::Relaxed),
                path,
                key,
                expected,
                continuation: self.document_workflow.continuation_token(),
                phase: Phase::Preparing(job),
            })));
        self.document_workflow.modal_focus = crate::child_view::ModalFocus::default();
        context.request_repaint();
    }

    pub(super) fn show_save_conflict(&mut self, context: &egui::Context) {
        let Some(bounds) = context.input(|input| input.viewport().inner_rect) else {
            return;
        };
        let Some(AppModal::SaveConflict(dialog)) = self.document_workflow.modal_mut() else {
            return;
        };
        let phase = std::mem::discriminant(&dialog.phase);
        let automatic = dialog.poll();
        let child = scoped_child_viewport_id(context, SALT);
        if automatic.is_some() || std::mem::discriminant(&dialog.phase) != phase {
            context.request_repaint_of(child);
        }
        if let Some(action) = automatic {
            self.resolve_save_conflict(action, context);
        }
        let Some(AppModal::SaveConflict(dialog)) = self.document_workflow.modal() else {
            return;
        };
        let id = dialog.id;
        let style = context.style_of(context.theme());
        self.show_owned_child(
            context,
            ChildViewSpec::modal(SALT, "File changed on disk", bounds, "modal"),
            context.theme(),
            &style,
            move |app, ui, input| {
                let Some(AppModal::SaveConflict(dialog)) = app.document_workflow.modal_mut() else {
                    return;
                };
                if dialog.id != id {
                    return;
                }
                let shortcuts = app.settings.effective_shortcuts();
                let mut action = None;
                let accept = matches!(&dialog.phase, Phase::Comparing(comparison)
                    if matches!(comparison.view, View::Edit { .. }) && comparison.can_save_merge())
                    && !crate::shortcuts::focused_widget_owns_dialog_return(ui.ctx(), &shortcuts);
                let shortcut = ui.input_mut(|input| {
                    crate::shortcuts::consume_dialog_action(input, &shortcuts, |action| {
                        action == ShortcutAction::CancelDialog || accept
                    })
                });
                if input.close_requested || shortcut == Some(ShortcutAction::CancelDialog) {
                    action = Some(Action::Cancel);
                } else if shortcut == Some(ShortcutAction::AcceptDialog) {
                    action.get_or_insert(Action::SaveMerge);
                }
                ui.painter()
                    .rect_filled(ui.max_rect(), 0.0, Color32::from_black_alpha(64));
                egui::Area::new(viewport_scoped_id(ui.ctx(), "save-conflict-card"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(ui.ctx(), |ui| {
                        theme::dialog_card_frame(ui.style()).show(ui, |ui| {
                            ui.set_width((bounds.width() - 48.0).clamp(1.0, 960.0));
                            if let Some(clicked) =
                                show_review(ui, dialog, &app.settings, bounds.height())
                            {
                                action.get_or_insert(clicked);
                            }
                        });
                    });
                if let Some(action) = action {
                    let phase = std::mem::discriminant(&dialog.phase);
                    app.after_child_paint(ui.ctx(), move |app, context| {
                        if matches!(app.document_workflow.modal(), Some(AppModal::SaveConflict(dialog))
                            if dialog.id == id && (matches!(action, Action::Cancel)
                                || std::mem::discriminant(&dialog.phase) == phase))
                        {
                            app.resolve_save_conflict(action, context);
                            if matches!(app.document_workflow.modal(), Some(AppModal::SaveConflict(_))) {
                                context.request_repaint_of(child);
                            }
                        }
                    });
                }
            },
        );
    }

    fn resolve_save_conflict(&mut self, action: Action, context: &egui::Context) {
        let Some(AppModal::SaveConflict(mut dialog)) = self.document_workflow.take_modal() else {
            return;
        };
        let path = dialog.path.clone();
        let current = !self.tabs.is_empty()
            && self.document().key() == dialog.key
            && self.document().disk_fingerprint() == dialog.expected
            && self.document_workflow.continuation_token() == dialog.continuation
            && self
                .document()
                .path()
                .as_deref()
                .is_some_and(|active| same_path(active, &path));
        if current && matches!(action, Action::VerifyDisk) {
            dialog.verify_disk(context);
            self.document_workflow
                .set_modal(AppModal::SaveConflict(dialog));
            return;
        }
        if current && let Action::CompareNewerDisk(observed) = action {
            self.present_save_conflict(path, Some(observed), context);
            self.report_action(NoticeKind::Info, "Comparing the newer version on disk");
            return;
        }
        self.document_workflow.clear_modal();
        crate::window_host::return_focus(context);
        let continuation = dialog.continuation;
        let result = match (current, action, dialog.comparison()) {
            (_, Action::Cancel, _) => Ok(false),
            (false, _, _) => Err("The editor changed while reviewing the disk version.".into()),
            (true, Action::KeepEditor, Some(comparison)) => {
                Ok(self.save_reviewed_version(path, comparison.fingerprint, context))
            }
            (true, Action::SaveMerge, Some(comparison)) if comparison.can_save_merge() => self
                .adopt_reviewed_source(&comparison.draft, &comparison, context)
                .map(|()| self.save_reviewed_version(path, comparison.fingerprint, context)),
            (true, Action::TakeDisk, Some(comparison)) => self
                .adopt_reviewed_source(&comparison.diff.before, &comparison, context)
                .map(|()| {
                    let dirty = self.document().is_dirty();
                    if let Some(mut pending) = self
                        .document_workflow
                        .complete_disk_choice(continuation, dirty)
                    {
                        pending.key = self.document().key();
                        self.document_workflow.queue_action(pending);
                    }
                    self.report_action(NoticeKind::Success, "Loaded the disk version");
                    true
                }),
            _ => Ok(false),
        };
        if !matches!(result, Ok(true)) {
            if continuation == self.document_workflow.continuation_token() {
                self.document_workflow.cancel_continuation();
            }
            self.cancel_workspace_switch(context);
            self.schedule_autosave_if_needed();
        }
        if let Err(error) = result {
            self.show_file_error(error);
        }
        self.finish_document_dispatch();
        context.request_repaint();
    }

    fn save_reviewed_version(
        &mut self,
        path: PathBuf,
        fingerprint: u64,
        context: &egui::Context,
    ) -> bool {
        self.tabs.active_id().is_some_and(|tab| {
            self.submit_save_prepared(
                tab,
                path,
                SaveIntent::ExplicitConfirmed {
                    observed: Some(fingerprint),
                },
                false,
                context,
            )
        })
    }

    fn adopt_reviewed_source(
        &mut self,
        source: &str,
        comparison: &Comparison,
        context: &egui::Context,
    ) -> Result<(), String> {
        let cursor = self.editor_snapshot(context).cursor;
        let change = self
            .document()
            .prepare_external_change(source, &comparison.diff.before, comparison.fingerprint)
            .or_else(|_| {
                self.document().prepare_external_change_without_projection(
                    source,
                    &comparison.diff.before,
                    comparison.fingerprint,
                )
            })
            .map_err(|error| error.to_string())?;
        self.document_mut()
            .commit_external_change(change, cursor)
            .map_err(|error| error.to_string())?;
        let cursor = clamp_cursor_range(cursor, self.document().source().chars().count());
        self.store_editor_cursor(context, cursor);
        self.external_file_change_notice = None;
        self.activity.save_error = None;
        self.mark_edited();
        if !self.document().is_dirty()
            && let Some(tab) = self.tabs.active_id()
        {
            self.set_tab_autosave(tab, None);
        }
        Ok(())
    }
}

fn show_review(
    ui: &mut egui::Ui,
    dialog: &mut Dialog,
    settings: &AppSettings,
    height: f32,
) -> Option<Action> {
    ui.strong("File changed on disk");
    ui.label(
        dialog
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy(),
    );
    let Phase::Comparing(comparison) = &mut dialog.phase else {
        match &dialog.phase {
            Phase::Failed(error) => {
                ui.label(error);
            }
            Phase::CheckingDisk { .. } => {
                ui.label("Checking the disk version…");
            }
            _ => {
                ui.label("Comparing versions…");
            }
        }
        return button(ui, "cancel", "Cancel", true).then_some(Action::Cancel);
    };
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        if button(ui, "use_disk", "Use Disk Version", true) {
            action = Some(Action::VerifyDisk);
        }
        if button(ui, "keep_editor", "Keep Editor Version", true) {
            action = Some(Action::KeepEditor);
        }
        if comparison.view == View::Compare {
            if button(ui, "edit", "Edit Merge", true) {
                comparison.view = View::Edit { focus: true };
            }
        } else if button(ui, "compare", "Compare Versions", true) {
            comparison.view = View::Compare;
        }
        if (matches!(comparison.view, View::Edit { .. }) || !comparison.manual_merge)
            && button(ui, "save_merge", "Save Merge", comparison.can_save_merge())
        {
            action = Some(Action::SaveMerge);
        }
        if button(ui, "cancel", "Cancel", true) {
            action = Some(Action::Cancel);
        }
    });
    if let Some(error) = &comparison.error {
        ui.colored_label(ui.visuals().error_fg_color, error);
    } else if comparison.manual_merge {
        ui.label("Some changes overlap. Edit the merge before saving.");
    }
    let width = ui.available_width().max(1.0);
    ui.allocate_ui(egui::vec2(width, (height - 196.0).max(100.0)), |ui| {
        if let View::Edit { focus } = &mut comparison.view {
            let language = dialog
                .path
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or("txt");
            egui::ScrollArea::both()
                .id_salt("save-conflict-editor")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let response = code_editor::editor(
                        ui,
                        "save-conflict-draft",
                        &mut comparison.draft,
                        language,
                        settings,
                        8,
                    );
                    if std::mem::take(focus) {
                        response.request_focus();
                    }
                    if response.changed() {
                        comparison.draft_changed = true;
                    }
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    crate::desktop_test::observe("save_conflict.editor", &response);
                });
        } else {
            if settings.git_diff_style == crate::settings::GitDiffStyle::SideBySide {
                ui.columns(2, |columns| {
                    columns[0].label("On disk");
                    columns[1].label("Editor");
                });
            } else {
                ui.label("On disk → Editor");
            }
            full_view::show_styled_comparison(
                ui,
                &comparison.diff,
                egui::Id::new(("save-conflict-diff", comparison.fingerprint)),
                &dialog.path,
                settings,
            );
        }
    });
    action
}

fn button(ui: &mut egui::Ui, _id: &str, text: &str, enabled: bool) -> bool {
    let response = ui.add_enabled(enabled, egui::Button::new(text));
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe(&format!("save_conflict.{_id}"), &response);
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prepare(
        root: &Path,
        original: &str,
        editor: &str,
        disk: &str,
    ) -> (EditorApp, egui::Context, PathBuf) {
        let context = egui::Context::default();
        let path = root.join("paper.tex");
        fs::write(&path, original).unwrap();
        let mut app = EditorApp::dormant_for_tests(&context, root.to_owned());
        app.snapshot_scene = None;
        app.document_mut().replace_loaded_unprojected(
            original.into(),
            path.clone(),
            DocumentKind::Tex,
            Some(fingerprint(original.as_bytes())),
        );
        app.document_mut()
            .edit(CCursorRange::default(), |text| *text = editor.into());
        fs::write(&path, disk).unwrap();
        assert!(app.save_to(path.clone(), &context));
        app.finish_save_for_test(&context);
        assert_eq!(fs::read_to_string(&path).unwrap(), disk);
        (app, context, path)
    }

    fn ready(app: &mut EditorApp) -> &Comparison {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let Some(AppModal::SaveConflict(dialog)) = app.document_workflow.modal_mut() else {
                panic!("missing disk comparison")
            };
            assert!(dialog.poll().is_none());
            if matches!(dialog.phase, Phase::Comparing(_)) {
                break;
            }
            if let Phase::Failed(error) = &dialog.phase {
                panic!("disk comparison failed: {error}");
            }
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        let Some(AppModal::SaveConflict(dialog)) = app.document_workflow.modal() else {
            unreachable!()
        };
        let Phase::Comparing(comparison) = &dialog.phase else {
            unreachable!()
        };
        comparison
    }

    fn checked_action(app: &mut EditorApp) -> Action {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let Some(AppModal::SaveConflict(dialog)) = app.document_workflow.modal_mut() else {
                panic!("missing disk comparison")
            };
            if let Some(action) = dialog.poll() {
                return action;
            }
            assert!(matches!(dialog.phase, Phase::CheckingDisk { .. }));
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
    }

    #[test]
    fn save_conflict_merges_disjoint_edits_using_the_last_saved_version() {
        let root = tempfile::tempdir().unwrap();
        let (mut app, context, path) = prepare(
            root.path(),
            "start\nmiddle\nend\n",
            "our start\nmiddle\nend\n",
            "start\nmiddle\ndisk end\n",
        );
        assert!(!app.save_to(path.clone(), &context));
        let comparison = ready(&mut app);
        assert_eq!(comparison.diff.before, "start\nmiddle\ndisk end\n");
        assert_eq!(comparison.diff.current, "our start\nmiddle\nend\n");
        assert_eq!(comparison.draft, "our start\nmiddle\ndisk end\n");
        assert!(comparison.can_save_merge());
        app.resolve_save_conflict(Action::SaveMerge, &context);
        app.finish_save_for_test(&context);
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            "our start\nmiddle\ndisk end\n"
        );
        assert!(!app.is_dirty());
    }

    #[test]
    fn use_disk_rechecks_the_version_and_updates_the_clean_baseline() {
        let root = tempfile::tempdir().unwrap();
        let (mut app, context, path) = prepare(root.path(), "base", "editor", "disk");
        let comparison = ready(&mut app);
        assert!(comparison.manual_merge);
        assert!(!comparison.can_save_merge());
        fs::write(&path, "more recent").unwrap();
        app.resolve_save_conflict(Action::VerifyDisk, &context);
        let action = checked_action(&mut app);
        assert!(matches!(action, Action::CompareNewerDisk(_)));
        app.resolve_save_conflict(action, &context);
        assert_eq!(app.document().source(), "editor");
        assert!(app.is_dirty());
        assert_eq!(ready(&mut app).diff.before, "more recent");
        app.resolve_save_conflict(Action::VerifyDisk, &context);
        let action = checked_action(&mut app);
        assert!(matches!(action, Action::TakeDisk));
        app.resolve_save_conflict(action, &context);
        assert_eq!(app.document().source(), "more recent");
        assert_eq!(
            app.document().disk_fingerprint(),
            Some(fingerprint(b"more recent"))
        );
        assert!(!app.is_dirty());
        assert_eq!(fs::read_to_string(path).unwrap(), "more recent");
    }

    #[test]
    fn a_review_for_an_older_editor_revision_cannot_apply() {
        let root = tempfile::tempdir().unwrap();
        let (mut app, context, path) = prepare(root.path(), "base", "editor", "disk");
        ready(&mut app);
        app.document_mut()
            .edit(CCursorRange::default(), |source| source.push('!'));
        app.resolve_save_conflict(Action::KeepEditor, &context);
        assert_eq!(app.document().source(), "editor!");
        assert_eq!(fs::read_to_string(path).unwrap(), "disk");
        assert!(!app.local_save.is_running());
    }
}
