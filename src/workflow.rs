use std::{
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::Arc,
    task::{Context as TaskContext, Poll, Wake, Waker},
    time::Duration,
};
use tiptoptyp_core::text::LspRange;

use eframe::egui;
use rfd::FileHandle;

use crate::document::{DocumentKey, DocumentKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoticeKind {
    Info,
    Success,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DocumentDialogTarget {
    OpenFile,
    OpenFileInNewWindow,
    OpenFolder,
    SaveAs { kind: DocumentKind },
}

pub(crate) fn document_save_defaults(
    document: &crate::document::DocumentSession,
) -> (DocumentKind, String) {
    let kind = document.kind();
    let name = if document.path().is_none() && kind == DocumentKind::Text {
        "Untitled".into()
    } else {
        document.name()
    };
    (kind, name)
}

pub(crate) fn source_save_path(mut path: PathBuf, kind: DocumentKind) -> PathBuf {
    if path.extension().is_none()
        && let Some(language) = kind.typesetting_language()
    {
        path.set_extension(language.extension());
    }
    path
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct DocumentDialogRequest {
    pub(crate) target: DocumentDialogTarget,
    pub(crate) key: DocumentKey,
}

pub(crate) type PendingDocumentDialog = PendingDialog<DocumentDialogRequest>;

pub(crate) struct PendingDialog<T> {
    request: T,
    future: Pin<Box<dyn Future<Output = Option<FileHandle>>>>,
}

impl<T> PendingDialog<T> {
    pub(crate) fn new(
        request: T,
        future: impl Future<Output = Option<FileHandle>> + 'static,
    ) -> Self {
        Self {
            request,
            future: Box::pin(future),
        }
    }
}

pub(crate) enum DialogPoll<T> {
    Idle,
    Pending,
    Ready {
        request: T,
        selection: Option<FileHandle>,
    },
}

struct EguiFutureWake {
    context: egui::Context,
    viewport: egui::ViewportId,
}

impl Wake for EguiFutureWake {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.context.request_repaint_of(self.viewport);
    }
}

/// Polls one native async file dialog and consumes it exactly once on
/// completion. All document, export, and presentation pickers share this
/// waker/repaint behavior rather than maintaining separate polling loops.
pub(crate) fn poll_dialog<T>(
    pending: &mut Option<PendingDialog<T>>,
    context: &egui::Context,
) -> DialogPoll<T> {
    let Some(dialog) = pending.as_mut() else {
        return DialogPoll::Idle;
    };
    let waker = Waker::from(Arc::new(EguiFutureWake {
        context: context.clone(),
        viewport: context.viewport_id(),
    }));
    let mut task_context = TaskContext::from_waker(&waker);
    let Poll::Ready(selection) = dialog.future.as_mut().poll(&mut task_context) else {
        context.request_repaint_after(Duration::from_millis(50));
        return DialogPoll::Pending;
    };
    let dialog = pending.take().expect("completed dialog remains installed");
    DialogPoll::Ready {
        request: dialog.request,
        selection,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PdfWriteIntent {
    Compile,
    CompileNew,
    Export,
}

impl PdfWriteIntent {
    pub(crate) const fn dialog_title(self) -> &'static str {
        match self {
            Self::Compile | Self::CompileNew => "Compile PDF",
            Self::Export => "Export PDF",
        }
    }

    pub(crate) const fn completed_verb(self) -> &'static str {
        match self {
            Self::Compile | Self::CompileNew => "Compiled",
            Self::Export => "Exported",
        }
    }

    pub(crate) const fn queued_message(self) -> &'static str {
        match self {
            Self::Compile | Self::CompileNew => "Compile queued for the next successful build",
            Self::Export => "Export queued for the next successful build",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingExport {
    /// The adjacent Compile destination follows a resolved TeX root. An
    /// explicitly chosen destination never changes after admission.
    pub(crate) automatic_destination: bool,
    pub(crate) path: PathBuf,
    pub(crate) source: PdfSource,
    pub(crate) intent: PdfWriteIntent,
    /// When present, an already-cached artifact was known to precede a queued
    /// rebuild. The export must wait for a strictly newer compiler generation
    /// instead of materializing those stale bytes.
    pub(crate) after_artifact_generation: Option<u64>,
}

/// Tabs have independent epoch counters. A PDF operation belongs to its
/// preview tab as well as that document's lifetime, never to the active editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PdfSource {
    pub(crate) tab: Option<u64>,
    pub(crate) epoch: u64,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ExportDialogRequest {
    pub(crate) source: PdfSource,
    pub(crate) intent: PdfWriteIntent,
}

impl PendingDialog<ExportDialogRequest> {
    pub(crate) fn rekey_pdf_source(&mut self, tab: Option<u64>, old_epoch: u64, new_epoch: u64) {
        if self.request.source
            == (PdfSource {
                tab,
                epoch: old_epoch,
            })
        {
            self.request.source.epoch = new_epoch;
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum DeferredDocumentAction {
    New,
    OpenFileDialog,
    OpenFolderDialog,
    CloseWindow,
    CloseTab,
    LoadPath(PathBuf),
    OpenFolder(PathBuf),
    ApproveWorkspaceSwitch,
    FollowFileLink {
        path: PathBuf,
        page: Option<usize>,
        source_position: Option<(usize, usize)>,
    },
    FollowTinymistLocation {
        path: PathBuf,
        selection: Option<LspRange>,
    },
    SaveThen(Box<PendingDocumentAction>),
    ForceSave {
        path: PathBuf,
        key: DocumentKey,
        expected_disk_fingerprint: Option<u64>,
        observed_disk_fingerprint: Option<u64>,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct PendingDocumentAction {
    pub(crate) action: DeferredDocumentAction,
    pub(crate) key: DocumentKey,
    pub(crate) allow_discard: bool,
    pub(crate) description: String,
}

#[derive(Debug)]
pub(crate) enum AppModal {
    RevertGit {
        message: String,
        request: crate::git::RevertRequest,
    },
    DeleteFile {
        message: String,
        path: PathBuf,
    },
    UninstallPackage {
        message: String,
        installation: crate::package_catalog::PackageInstallation,
    },
    Alert {
        title: String,
        message: String,
        kind: NoticeKind,
    },
    Unsaved {
        message: String,
        pending: PendingDocumentAction,
    },
    SaveConflict(Box<crate::app::save_conflict::Dialog>),
    Overwrite {
        message: String,
        path: PathBuf,
        key: DocumentKey,
        expected_disk_fingerprint: Option<u64>,
        observed_disk_fingerprint: Option<u64>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppModalChoice {
    Primary,
    Secondary,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveDomain {
    Local,
    Overleaf,
    Offline,
}

/// Admission identity, distinct from document revisions and protocol request
/// numbers. Repeated saves of unchanged text still own different operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SaveOperationId {
    owner: tiptoptyp_core::document::WindowSessionId,
    serial: u64,
}

impl SaveOperationId {
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(crate) fn value(self) -> u64 {
        self.serial
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SaveOperation {
    pub(crate) id: SaveOperationId,
    pub(crate) key: DocumentKey,
    pub(crate) domain: SaveDomain,
}

#[derive(Default)]
enum SaveState {
    #[default]
    Idle,
    Writing(SaveOperation),
}

/// Owns document replacement, save continuation, modal, and file-dialog
/// lifecycles. Every asynchronous action carries a `DocumentKey`, preventing
/// it from applying to a replacement document or a newer revision.
#[derive(Default)]
pub(crate) struct DocumentWorkflow {
    save: SaveState,
    next_save: u64,
    flow:
        tiptoptyp_core::workflow::Workflow<PendingDocumentAction, AppModal, PendingDocumentDialog>,
    modal_revision: u64,
    pub(crate) modal_focus: crate::child_view::ModalFocus,
    pub(crate) pending_export: Option<PendingExport>,
    pub(crate) pending_export_dialog: Option<PendingDialog<ExportDialogRequest>>,
    close_permit: Option<DocumentKey>,
    deferred_errors: std::collections::VecDeque<AppModal>,
}

impl DocumentWorkflow {
    /// The document workflow owns admission; each IO/protocol adapter retains
    /// this operation token until its own terminal completion or cancellation.
    pub(crate) fn begin_save(
        &mut self,
        key: DocumentKey,
        domain: SaveDomain,
    ) -> Result<SaveOperationId, &'static str> {
        if self.save_in_flight() {
            return Err("A document save is already in progress");
        }
        let next = self
            .next_save
            .checked_add(1)
            .ok_or("Document save identities exhausted")?;
        let id = SaveOperationId {
            owner: key.owner,
            serial: next,
        };
        self.next_save = next;
        self.save = SaveState::Writing(SaveOperation { id, key, domain });
        Ok(id)
    }

    /// A late acknowledgement or old writer can never release a newer save.
    pub(crate) fn end_save(&mut self, id: SaveOperationId) -> bool {
        if !matches!(self.save, SaveState::Writing(operation) if operation.id == id) {
            return false;
        }
        self.save = SaveState::Idle;
        true
    }

    pub(crate) fn current_save(&self) -> Option<SaveOperation> {
        match self.save {
            SaveState::Idle => None,
            SaveState::Writing(operation) => Some(operation),
        }
    }

    pub(crate) fn save_in_flight(&self) -> bool {
        matches!(self.save, SaveState::Writing(_))
    }

    pub(crate) fn complete_save(
        &mut self,
        token: Option<tiptoptyp_core::workflow::SaveContinuationToken>,
        document: &mut crate::document::DocumentSession,
        receipt: tiptoptyp::mitex_document::SaveReceipt,
        synchronized: bool,
    ) -> Result<Option<PendingDocumentAction>, &'static str> {
        let status = document.record_save(receipt);
        self.flow
            .complete_save(token, status, document.is_dirty(), synchronized)
    }
    pub(crate) fn continuation_token(
        &self,
    ) -> Option<tiptoptyp_core::workflow::SaveContinuationToken> {
        self.flow.continuation_token()
    }
    pub(crate) fn allow_close_for(&mut self, key: DocumentKey) {
        self.close_permit = Some(key);
    }
    pub(crate) fn revoke_close(&mut self) {
        self.close_permit = None;
    }
    pub(crate) fn may_close(&self, key: DocumentKey) -> bool {
        self.close_permit == Some(key)
    }
    pub(crate) fn take_modal(&mut self) -> Option<AppModal> {
        self.flow.take_prompt()
    }
    pub(crate) fn modal(&self) -> Option<&AppModal> {
        self.flow.prompt()
    }
    pub(crate) fn modal_mut(&mut self) -> Option<&mut AppModal> {
        self.flow.prompt_mut()
    }
    pub(crate) fn complete_disk_choice(
        &mut self,
        token: Option<tiptoptyp_core::workflow::SaveContinuationToken>,
        dirty: bool,
    ) -> Option<PendingDocumentAction> {
        self.flow.complete_disk_choice(token, dirty)
    }
    pub(crate) fn set_modal(&mut self, modal: AppModal) {
        // An operation already owning a native dialog is not replaced by a
        // second document operation. Its completion remains authoritative.
        if self.flow.show_prompt(modal).is_ok() {
            self.modal_revision = self.modal_revision.wrapping_add(1);
        }
    }

    pub(crate) fn modal_revision(&self) -> u64 {
        self.modal_revision
    }

    pub(crate) fn queue_action(&mut self, action: PendingDocumentAction) {
        let _ = self.flow.queue(action);
    }
    pub(crate) fn take_action(&mut self) -> Option<PendingDocumentAction> {
        self.flow.take_action()
    }
    pub(crate) fn continue_after_save(&mut self, action: PendingDocumentAction) {
        let _ = self.flow.continue_after_save(action);
    }
    pub(crate) fn cancel_continuation(&mut self) {
        self.flow.cancel_continuation();
    }
    #[cfg(test)]
    pub(crate) fn has_continuation(&self) -> bool {
        self.flow.has_continuation()
    }
    pub(crate) fn has_dialog(&self) -> bool {
        self.flow.has_dialog()
    }
    pub(crate) fn start_dialog(&mut self, dialog: PendingDocumentDialog) {
        let _ = self.flow.choose(dialog);
    }
    pub(crate) fn finish_dispatch(&mut self) {
        if self.save_in_flight() {
            return;
        }
        self.flow.finish_dispatch();
        if !self.flow.is_busy()
            && let Some(modal) = self.deferred_errors.pop_front()
        {
            self.set_modal(modal);
        }
    }
    pub(crate) fn poll_document_dialog(
        &mut self,
        context: &egui::Context,
    ) -> DialogPoll<DocumentDialogRequest> {
        let mut dialog = self.flow.take_dialog();
        let result = poll_dialog(&mut dialog, context);
        if let Some(dialog) = dialog {
            self.start_dialog(dialog);
        }
        result
    }
    pub(crate) fn is_busy(&self, rename_active: bool, tool_picker_active: bool) -> bool {
        self.save_in_flight() || self.is_transaction_busy(rename_active, tool_picker_active)
    }
    /// A background save can pause navigation without cancelling its owner.
    /// Prompts, dialogs and queued document actions still own the transaction.
    pub(crate) fn is_transaction_busy(
        &self,
        rename_active: bool,
        tool_picker_active: bool,
    ) -> bool {
        self.flow.is_busy()
            || rename_active
            || self.pending_export_dialog.is_some()
            || tool_picker_active
    }

    pub(crate) fn queue_replacement(
        &mut self,
        key: DocumentKey,
        dirty: bool,
        document_name: &str,
        action: DeferredDocumentAction,
        description: &str,
    ) -> bool {
        if self.is_busy(false, false) {
            return false;
        }
        let pending = PendingDocumentAction {
            action,
            key,
            allow_discard: false,
            description: description.to_owned(),
        };
        if dirty {
            self.present_unsaved(key, document_name, pending);
        } else {
            self.queue_action(pending);
        }
        true
    }

    pub(crate) fn present_unsaved(
        &mut self,
        key: DocumentKey,
        document_name: &str,
        mut pending: PendingDocumentAction,
    ) {
        pending.key = key;
        pending.allow_discard = false;
        self.set_modal(AppModal::Unsaved {
            message: format!(
                "Save changes to {document_name} before {}?",
                pending.description
            ),
            pending,
        });
        self.modal_focus = crate::child_view::ModalFocus::default();
    }

    pub(crate) fn present_error(&mut self, message: String) {
        self.flow.cancel_continuation();
        let modal = AppModal::Alert {
            title: "error".to_owned(),
            message,
            kind: NoticeKind::Error,
        };
        if let Err(modal) = self.flow.show_prompt(modal) {
            self.deferred_errors.push_back(modal);
        } else {
            self.modal_revision = self.modal_revision.wrapping_add(1);
        }
        self.modal_focus = crate::child_view::ModalFocus::default();
    }

    pub(crate) fn clear_modal(&mut self) {
        self.flow.clear_prompt();
        self.modal_focus = crate::child_view::ModalFocus::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_as_retains_the_source_language_and_explicit_extensions() {
        for (kind, expected) in [
            (DocumentKind::Typst, "paper.typ"),
            (DocumentKind::Tex, "paper.tex"),
            (DocumentKind::Text, "paper"),
        ] {
            assert_eq!(
                source_save_path("paper".into(), kind),
                PathBuf::from(expected)
            );
            assert_eq!(
                source_save_path("paper.txt".into(), kind),
                PathBuf::from("paper.txt")
            );
        }
    }

    const KEY: DocumentKey = DocumentKey {
        owner: tiptoptyp_core::document::WindowSessionId::new(1),
        epoch: 3,
        revision: 8,
    };

    #[test]
    fn save_admission_is_exclusive_across_domains_and_stale_completion_cannot_release_it() {
        let mut workflow = DocumentWorkflow::default();
        assert!(!workflow.save_in_flight());
        assert_eq!(workflow.current_save(), None);
        let mut previous = None;
        for domain in [SaveDomain::Local, SaveDomain::Overleaf, SaveDomain::Offline] {
            let id = workflow.begin_save(KEY, domain).unwrap();
            assert_eq!(
                workflow.current_save(),
                Some(SaveOperation {
                    id,
                    key: KEY,
                    domain
                })
            );
            assert!(workflow.save_in_flight());
            assert!(workflow.is_busy(false, false));
            for rejected in [SaveDomain::Local, SaveDomain::Overleaf, SaveDomain::Offline] {
                assert!(workflow.begin_save(KEY, rejected).is_err());
                assert_eq!(workflow.current_save().unwrap().id, id);
            }
            if let Some(previous) = previous {
                assert_ne!(
                    id, previous,
                    "unchanged source does not reuse save identity"
                );
                assert!(!workflow.end_save(previous));
                assert_eq!(workflow.current_save().unwrap().id, id);
            }
            assert!(workflow.end_save(id));
            assert!(!workflow.end_save(id));
            assert!(!workflow.save_in_flight());
            assert!(!workflow.is_busy(false, false));
            previous = Some(id);
        }
    }

    #[test]
    fn a_running_save_holds_dispatch_without_cancelling_its_save_continuation() {
        let mut workflow = DocumentWorkflow::default();
        workflow.queue_action(PendingDocumentAction {
            action: DeferredDocumentAction::CloseWindow,
            key: KEY,
            allow_discard: false,
            description: "closing".into(),
        });
        workflow.take_action().unwrap();
        close_after_save(&mut workflow, KEY);
        let continuation = workflow.continuation_token();
        let id = workflow.begin_save(KEY, SaveDomain::Local).unwrap();
        workflow.finish_dispatch();
        assert_eq!(workflow.continuation_token(), continuation);
        assert!(workflow.end_save(id));
        workflow.cancel_continuation();
        workflow.finish_dispatch();
        assert!(!workflow.is_busy(false, false));
    }

    #[test]
    fn save_operation_id_exhaustion_rejects_admission_without_reusing_an_old_id() {
        let mut workflow = DocumentWorkflow {
            next_save: u64::MAX,
            ..Default::default()
        };
        assert!(workflow.begin_save(KEY, SaveDomain::Local).is_err());
        assert_eq!(workflow.current_save(), None);
        assert!(!workflow.save_in_flight());
    }

    #[test]
    fn equal_sequence_numbers_from_other_windows_cannot_release_save_ownership() {
        let mut first = DocumentWorkflow::default();
        let mut second = DocumentWorkflow::default();
        let other = DocumentKey {
            owner: tiptoptyp_core::document::WindowSessionId::new(2),
            ..KEY
        };
        let first_id = first.begin_save(KEY, SaveDomain::Local).unwrap();
        let second_id = second.begin_save(other, SaveDomain::Local).unwrap();
        assert_ne!(first_id, second_id);
        assert!(!first.end_save(second_id));
        assert!(!second.end_save(first_id));
        assert_eq!(first.current_save().unwrap().id, first_id);
        assert_eq!(second.current_save().unwrap().id, second_id);
        assert!(first.end_save(first_id));
        assert!(second.end_save(second_id));
    }

    fn save_fixture() -> crate::document::DocumentSession {
        let mut document = crate::document::DocumentSession::new(
            tiptoptyp_core::document::WindowSessionId::new(1),
            "saved",
            crate::document::DocumentKind::Text,
        );
        document
            .replace_loaded(
                "saved".into(),
                "draft.txt".into(),
                crate::document::DocumentKind::Text,
                Some(1),
            )
            .unwrap();
        document
    }

    fn close_after_save(flow: &mut DocumentWorkflow, key: DocumentKey) {
        flow.continue_after_save(PendingDocumentAction {
            action: DeferredDocumentAction::CloseWindow,
            key,
            allow_discard: false,
            description: "closing".into(),
        });
    }

    #[test]
    fn edit_during_save_records_written_bytes_but_cannot_release_close() {
        let mut document = save_fixture();
        let mut flow = DocumentWorkflow::default();
        close_after_save(&mut flow, document.key());
        let request = document
            .prepare_save("draft.txt".into(), document.kind())
            .unwrap();
        document.edit(egui::text::CCursorRange::default(), |source| {
            source.push_str(" later")
        });
        assert!(
            flow.complete_save(
                flow.continuation_token(),
                &mut document,
                request.committed(1),
                true
            )
            .unwrap()
            .is_none()
        );
        assert!(document.is_dirty());
        assert_eq!(document.saved_source(), "saved");
        assert_eq!(document.source(), "saved later");
        assert!(!flow.may_close(document.key()));
        assert!(!flow.has_continuation());
    }

    #[test]
    fn overlapping_same_path_receipts_release_only_the_authoritative_close_once() {
        let mut document = save_fixture();
        let older = document
            .prepare_save("draft.txt".into(), document.kind())
            .unwrap();
        document.edit(egui::text::CCursorRange::default(), |source| {
            source.push_str(" newer")
        });
        let newer = document
            .prepare_save("draft.txt".into(), document.kind())
            .unwrap();
        document.record_save(newer.committed(2)).unwrap();
        let mut flow = DocumentWorkflow::default();
        close_after_save(&mut flow, document.key());
        assert!(
            flow.complete_save(
                flow.continuation_token(),
                &mut document,
                older.committed(1),
                true
            )
            .unwrap()
            .is_none()
        );
        assert!(flow.has_continuation());
        assert_eq!(document.saved_source(), "saved newer");
        assert_eq!(document.disk_fingerprint(), Some(2));
        let authoritative = document
            .prepare_save("draft.txt".into(), document.kind())
            .unwrap();
        let action = flow
            .complete_save(
                flow.continuation_token(),
                &mut document,
                authoritative.committed(2),
                true,
            )
            .unwrap()
            .unwrap();
        assert!(matches!(action.action, DeferredDocumentAction::CloseWindow));
        assert_eq!(action.key, document.key());
        assert!(!flow.has_continuation());
        assert!(
            !flow.may_close(document.key()),
            "completion returns intent, not a native close permit"
        );
    }

    #[test]
    fn failed_and_uncertain_writes_never_release_a_close() {
        for synchronized in [false, true] {
            let mut document = save_fixture();
            document.edit(egui::text::CCursorRange::default(), |source| {
                source.push_str(" edit")
            });
            let mut flow = DocumentWorkflow::default();
            close_after_save(&mut flow, document.key());
            let request = document
                .prepare_save("draft.txt".into(), document.kind())
                .unwrap();
            if synchronized {
                // Failed disk work must not manufacture a receipt. Exercise the
                // same explicit-save error adapter used by save_to_with_intent.
                drop(request);
                flow.present_error("write failed".into());
                assert!(document.is_dirty());
                assert_eq!(document.saved_source(), "saved");
            } else {
                assert!(
                    flow.complete_save(
                        flow.continuation_token(),
                        &mut document,
                        request.committed(2),
                        false
                    )
                    .unwrap()
                    .is_none()
                );
                assert!(
                    !document.is_dirty(),
                    "written bytes are recorded even when sync is uncertain"
                );
            }
            assert!(!flow.has_continuation());
            assert!(!flow.may_close(document.key()));
            assert!(flow.take_action().is_none());
        }
    }

    #[test]
    fn cancelled_close_and_replaced_owner_reject_late_completion_authority() {
        let mut document = save_fixture();
        let mut flow = DocumentWorkflow::default();
        close_after_save(&mut flow, document.key());
        let request = document
            .prepare_save("draft.txt".into(), document.kind())
            .unwrap();
        flow.cancel_continuation();
        assert!(
            flow.complete_save(
                flow.continuation_token(),
                &mut document,
                request.committed(1),
                true
            )
            .unwrap()
            .is_none()
        );
        assert!(!flow.may_close(document.key()));
        let request = document
            .prepare_save("draft.txt".into(), document.kind())
            .unwrap();
        let old_key = document.key();
        flow.allow_close_for(old_key);
        document.replace_unprojected_untitled("replacement");
        close_after_save(&mut flow, document.key());
        assert!(
            flow.complete_save(
                flow.continuation_token(),
                &mut document,
                request.committed(1),
                true
            )
            .is_err()
        );
        assert_eq!(document.source(), "replacement");
        assert!(!flow.may_close(document.key()));
        assert!(!flow.has_continuation());
    }

    #[test]
    fn asynchronous_dialog_wakes_its_own_window_after_focus_changes() {
        let context = egui::Context::default();
        let origin = egui::ViewportId::from_hash_of("dialog-owner");
        let other = egui::ViewportId::from_hash_of("another-editor");
        let saved = Arc::new(std::sync::Mutex::new(None::<Waker>));
        let future_waker = saved.clone();
        let mut pending = Some(PendingDialog::new(
            (),
            std::future::poll_fn(move |context| {
                *future_waker.lock().unwrap() = Some(context.waker().clone());
                Poll::Pending
            }),
        ));
        for viewport in [origin, origin, origin, other, other, other, origin, other] {
            let mut input = egui::RawInput {
                viewport_id: viewport,
                ..Default::default()
            };
            input.viewports.entry(viewport).or_default();
            let mut output = context.run_ui(input, |ui| {
                if viewport == origin {
                    assert!(matches!(
                        poll_dialog(&mut pending, ui.ctx()),
                        DialogPoll::Pending
                    ));
                }
            });
            output.textures_delta.clear();
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        context.set_request_repaint_callback(move |info| {
            sender.send(info.viewport_id).unwrap();
        });
        saved.lock().unwrap().take().unwrap().wake();
        assert_eq!(
            receiver.recv_timeout(Duration::from_secs(1)).unwrap(),
            origin
        );
    }

    #[test]
    fn dirty_replacement_becomes_a_keyed_unsaved_prompt() {
        let mut workflow = DocumentWorkflow::default();
        assert!(workflow.queue_replacement(
            KEY,
            true,
            "chapter.typ",
            DeferredDocumentAction::New,
            "creating a new document",
        ));
        let Some(AppModal::Unsaved { message, pending }) = workflow.modal() else {
            panic!("expected unsaved modal");
        };
        assert!(message.contains("chapter.typ"));
        assert_eq!(pending.key, KEY);
        assert!(workflow.take_action().is_none());
    }

    #[test]
    fn clean_replacement_is_queued_once() {
        let mut workflow = DocumentWorkflow::default();
        assert!(workflow.queue_replacement(
            KEY,
            false,
            "chapter.typ",
            DeferredDocumentAction::CloseWindow,
            "closing tiptoptyp",
        ));
        assert!(!workflow.queue_replacement(
            KEY,
            false,
            "chapter.typ",
            DeferredDocumentAction::New,
            "creating a new document",
        ));
        assert_eq!(workflow.take_action().unwrap().key, KEY);
    }

    #[test]
    fn dialog_poller_consumes_ready_future_once() {
        let context = egui::Context::default();
        let mut dialog = Some(PendingDialog::new(17, std::future::ready(None)));
        match poll_dialog(&mut dialog, &context) {
            DialogPoll::Ready { request, selection } => {
                assert_eq!(request, 17);
                assert!(selection.is_none());
            }
            DialogPoll::Idle | DialogPoll::Pending => panic!("ready dialog was not completed"),
        }
        assert!(dialog.is_none());
        assert!(matches!(
            poll_dialog(&mut dialog, &context),
            DialogPoll::Idle
        ));
    }
}
