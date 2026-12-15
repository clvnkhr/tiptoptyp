use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Request {
    OpenPdf {
        tab: u64,
        key: DocumentKey,
        dialog_owner: egui::ViewportId,
    },
    Source {
        source: PdfSource,
        revision: u64,
        after_generation: Option<u64>,
        dialog_owner: egui::ViewportId,
    },
}

impl EditorApp {
    pub(super) fn print_pdf_available(&self) -> bool {
        if self.overleaf.review.is_some() {
            return false;
        }
        if self.version_history.is_some() {
            return self.version_pdf_active();
        }
        self.document().kind() == DocumentKind::Pdf || self.source_preview_available()
    }

    fn print_source_artifact(&self) -> Option<&Arc<[u8]>> {
        let preview = &self.preview.content;
        let backend = self.live_preview_status_snapshot();
        if backend.effective_backend == crate::preview::PreviewBackend::Pdfium
            || (!backend.native_ready && preview.is_disk_preview())
            || (self.compile_deadline.is_none()
                && matches!(self.preview.status, PreviewStatus::Ready(_))
                && preview
                    .artifact_key()
                    .is_some_and(|key| key.revision == self.preview_document_revision()))
        {
            return preview.pdf();
        }
        None
    }

    pub(super) fn print_pdf(&mut self, context: &egui::Context, frame: Option<&eframe::Frame>) {
        if !self.print_pdf_available() {
            return;
        }
        if self.pending_print.is_some() {
            self.report_action(NoticeKind::Info, "Print is already waiting for the PDF");
            return;
        }
        let popout = scoped_child_viewport_id(context, "preview-window");
        let focused = focused_input_viewport(context);
        let dialog_owner = if self.preview_controls.popout.is_some()
            && (focused == popout
                || focused == crate::child_view::child_viewport_id(popout, preview_controls::SALT))
        {
            popout
        } else {
            context.viewport_id()
        };
        let historical = self
            .version_history
            .as_ref()
            .and_then(|history| history.preview_pdf())
            .map(|(path, bytes)| (path.to_path_buf(), bytes.clone()));
        if let Some((path, bytes)) = historical {
            self.present_pdf_print(&path, &bytes, context, dialog_owner, frame);
            return;
        }
        if self.print_open_pdf(context) {
            let Some(path) = self.document().path().clone() else {
                return;
            };
            if let Some(bytes) = self.asset_preview.content.pdf().cloned() {
                self.present_pdf_print(&path, &bytes, context, dialog_owner, frame);
            } else if let Some(tab) = self.tabs.active_id() {
                self.pending_print = Some(Request::OpenPdf {
                    tab,
                    key: self.document().key(),
                    dialog_owner,
                });
                self.report_action(NoticeKind::Info, "Print queued while the PDF opens");
                if self.asset_preview.status != PreviewStatus::Compiling {
                    self.asset_token.advance();
                    self.request_asset(path);
                }
            }
        } else if let Some(bytes) = self.print_source_artifact().cloned() {
            self.present_pdf_print(
                &self.preview_document_path(),
                &bytes,
                context,
                dialog_owner,
                frame,
            );
        } else if self.preview_document_kind() == DocumentKind::Tex
            && !self.settings.tex.build_enabled
        {
            self.report_action(
                NoticeKind::Info,
                "Enable TeX builds in Settings → TeX tools to print",
            );
        } else {
            let needs_request = !matches!(self.activity.build, crate::activity::Activity::Running)
                || !matches!(self.preview.status, PreviewStatus::Compiling)
                || self.reject_stale_tex_dependencies();
            self.pending_print = Some(Request::Source {
                source: self.pdf_output_source(),
                revision: self.preview_document_revision(),
                dialog_owner,
                after_generation: self
                    .preview
                    .content
                    .artifact_key()
                    .map(|key| key.generation),
            });
            self.report_action(NoticeKind::Info, "Print queued while the PDF builds");
            if needs_request {
                self.schedule_compile_now();
            }
        }
    }

    fn print_open_pdf(&self, context: &egui::Context) -> bool {
        self.document().kind() == DocumentKind::Pdf
            && match self.focused_preview_target(context) {
                Some(preview_controls::Target::Source) => false,
                Some(preview_controls::Target::Asset(_)) => true,
                None => !self.source_preview_available() || self.view_mode != ViewMode::Preview,
            }
    }

    pub(super) fn print_build_pending(&self) -> bool {
        matches!(
            self.pending_print,
            Some(Request::Source { source, revision, .. })
            if self.source_preview_available()
                && source == self.pdf_output_source()
                && revision == self.preview_document_revision()
        )
    }

    pub(super) fn poll_pdf_print(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let Some(request) = self.pending_print else {
            return;
        };
        let ready = match request {
            Request::OpenPdf {
                tab,
                key,
                dialog_owner,
            } if self.tabs.active_id() == Some(tab) && self.document().key() == key => self
                .asset_preview
                .content
                .pdf()
                .cloned()
                .zip(self.document().path().clone())
                .map(|(bytes, path)| (bytes, path, dialog_owner)),
            Request::Source {
                revision,
                after_generation,
                dialog_owner,
                ..
            } if self.print_build_pending() => self
                .preview
                .content
                .artifact_key()
                .filter(|key| {
                    key.revision == revision
                        && after_generation.is_none_or(|prior| key.generation > prior)
                })
                .and_then(|_| self.preview.content.pdf().cloned())
                .map(|bytes| (bytes, self.preview_document_path(), dialog_owner)),
            _ => {
                self.pending_print = None;
                self.report_action(
                    NoticeKind::Info,
                    "Print canceled because its source changed",
                );
                self.return_to_paused_compilation();
                return;
            }
        };
        if let Some((bytes, path, dialog_owner)) = ready {
            self.pending_print = None;
            self.present_pdf_print(&path, &bytes, context, dialog_owner, frame);
            if matches!(request, Request::Source { .. }) {
                self.return_to_paused_compilation();
            }
        }
    }

    pub(super) fn fail_pending_print(
        &mut self,
        target: preview_controls::Target,
        error: &str,
    ) -> bool {
        let failed = match target {
            preview_controls::Target::Source => self.print_build_pending(),
            preview_controls::Target::Asset(failed_key) => matches!(
                self.pending_print,
                Some(Request::OpenPdf { tab, key, .. })
                    if self.tabs.active_id() == Some(tab) && key == failed_key
            ),
        };
        if failed {
            self.pending_print = None;
            self.report_action(
                NoticeKind::Error,
                format!("Could not prepare PDF for printing. {error}"),
            );
            if target == preview_controls::Target::Source {
                self.return_to_paused_compilation();
            }
        }
        failed
    }

    fn present_pdf_print(
        &mut self,
        path: &Path,
        bytes: &[u8],
        context: &egui::Context,
        dialog_owner: egui::ViewportId,
        frame: Option<&eframe::Frame>,
    ) {
        #[cfg(target_os = "macos")]
        let result = crate::native_window::for_viewport(context, dialog_owner)
            .or_else(|| self.native_window_parent.clone())
            .or_else(|| frame.and_then(crate::native_window::NativeWindowHandle::from_owner))
            .ok_or_else(|| "The document window is unavailable".to_owned())
            .and_then(|window| window.print_pdf(path, bytes));
        #[cfg(not(target_os = "macos"))]
        let result = {
            let _ = (context, dialog_owner, frame);
            open_for_print(bytes)
        };
        match result {
            Ok(()) => {
                let name = path
                    .file_stem()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy();
                let message = if cfg!(target_os = "macos") {
                    format!("Opened print dialog for {name}")
                } else {
                    format!("Opened {name} in the system PDF viewer for printing")
                };
                self.report_action(NoticeKind::Info, message);
            }
            Err(error) => {
                self.report_action(NoticeKind::Error, format!("Could not print. {error}"))
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn open_for_print(bytes: &[u8]) -> Result<(), String> {
    use std::{cell::RefCell, io::Write, process::Command};

    thread_local! {
        static PRINT_DIRECTORY: RefCell<Option<tempfile::TempDir>> = const { RefCell::new(None) };
    }

    // Keep the file available to the independent viewer until the app exits.
    let path = PRINT_DIRECTORY
        .with_borrow_mut(|dir| -> std::io::Result<PathBuf> {
            let directory = match dir {
                Some(directory) => directory,
                None => dir.insert(
                    tempfile::Builder::new()
                        .prefix("tiptoptyp-print-")
                        .tempdir()?,
                ),
            };
            let mut file = tempfile::Builder::new()
                .suffix(".pdf")
                .tempfile_in(directory)?;
            file.write_all(bytes)?;
            let (_, path) = file.keep()?;
            Ok(path)
        })
        .map_err(|error| format!("Could not prepare the temporary PDF: {error}"))?;
    #[cfg(target_os = "windows")]
    let opener = "explorer.exe";
    #[cfg(not(target_os = "windows"))]
    let opener = "xdg-open";
    let mut child = Command::new(opener)
        .arg(path)
        .spawn()
        .map_err(|error| format!("Could not open the system PDF viewer: {error}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_joins_a_private_build_and_rejects_its_continuation_after_an_edit() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        let path = directory.path().join("draft.typ");
        app.document_mut().replace_loaded_unprojected(
            "Draft".into(),
            path.clone(),
            DocumentKind::Typst,
            None,
        );
        app.compilation_paused = true;
        app.lifecycle = DocumentLifecycle::Active;
        app.preview.status = PreviewStatus::Compiling;
        app.activity.build = crate::activity::Activity::Inactive("Paused");
        app.print_pdf(&context, None);
        assert!(app.print_build_pending());
        assert!(app.compile_deadline.is_some());
        assert!(app.preview_processing_enabled());
        assert!(app.may_run_compilation());
        assert!(app.document_workflow.pending_export.is_none());
        assert!(!path.with_extension("pdf").exists());

        app.document_mut()
            .edit(CCursorRange::default(), |source| source.push('!'));
        assert!(!app.print_build_pending());
        app.poll_pdf_print(&context, None);
        assert!(app.pending_print.is_none());
        assert!(!app.may_run_compilation());
        assert!(app.compilation_paused);
    }

    #[test]
    fn cached_visible_source_pdf_remains_printable_while_a_replacement_builds() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        app.preview.set_requested_backend(PreviewPreference::Pdfium);
        let shown: Arc<[u8]> = crate::pdf::test_pdf().into();
        app.preview.accept_artifact(
            ArtifactKey::unversioned(app.preview_document_revision()),
            shown.clone(),
        );
        app.preview.content.invalidate();
        app.preview.status = PreviewStatus::Compiling;
        assert!(Arc::ptr_eq(app.print_source_artifact().unwrap(), &shown));
    }
}
