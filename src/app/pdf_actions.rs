//! PDF disk output is separate from preview rendering and private build caches.
use super::pdf_output::PdfOutputStatus;
use super::*;

impl EditorApp {
    pub(super) fn pdf_output_source(&self) -> PdfSource {
        let tab = if self.source_preview_available() && self.tabs.uses_designated_preview() {
            self.tabs.preview_id()
        } else {
            self.tabs.active_id()
        };
        PdfSource {
            tab,
            epoch: self.tabs.pdf_record(tab).document.epoch(),
        }
    }

    pub(super) fn pdf_output_record(&self) -> &tabs::TabRecord {
        self.tabs.pdf_record(self.pdf_output_source().tab)
    }

    pub(super) fn pdf_output_record_mut(&mut self) -> &mut tabs::TabRecord {
        let tab = self.pdf_output_source().tab;
        self.tabs.pdf_record_mut(tab)
    }

    pub(super) fn pdf_output_key(&self) -> DocumentKey {
        self.pdf_output_record().document.key()
    }

    pub(super) fn cancel_pdf_output_if_source_changed(&mut self) {
        let source = self.pdf_output_source();
        if self
            .document_workflow
            .pending_export
            .as_ref()
            .is_some_and(|pending| pending.source != source)
            && let Some(pending) = self.document_workflow.pending_export.take()
        {
            self.notice = Some(Notice {
                message: format!(
                    "Queued {} canceled because its source changed",
                    pending.intent.dialog_title()
                ),
                kind: NoticeKind::Info,
            });
        }
    }

    pub(super) fn fail_pending_pdf_output(&mut self, error: &str) -> bool {
        let source = self.pdf_output_source();
        let Some(pending) = self
            .document_workflow
            .pending_export
            .as_ref()
            .filter(|pending| pending.source == source)
        else {
            return false;
        };
        let action = match pending.intent {
            PdfWriteIntent::Compile | PdfWriteIntent::CompileNew => "Could not compile the PDF",
            PdfWriteIntent::Export => "Could not export the PDF",
        };
        self.document_workflow.pending_export = None;
        let key = self.pdf_output_key();
        self.pdf_output_record_mut()
            .pdf_output
            .failed(key, error.to_owned());
        self.report_action(NoticeKind::Error, format!("{action}. {error}"));
        true
    }

    pub(super) fn fail_preview_asset_load(&mut self, error: String) {
        self.asset_preview.status = PreviewStatus::Error;
        self.asset_preview.content.invalidate();
        let print_failed = self.fail_pending_print(
            preview_controls::Target::Asset(self.document().key()),
            &error,
        );
        let export_failed = !self.source_preview_available()
            && self.document().kind() == DocumentKind::Pdf
            && self.fail_pending_pdf_output(&error);
        if !print_failed && !export_failed {
            self.notice = Some(Notice {
                message: error,
                kind: NoticeKind::Error,
            });
        }
    }

    pub(super) fn await_open_pdf_for_export(&mut self) {
        self.report_action(NoticeKind::Info, "Export queued while the PDF opens");
        if self.asset_preview.status == PreviewStatus::Compiling {
            return;
        }
        if let Some(path) = self.document().path().clone() {
            self.asset_token.advance();
            self.request_asset(path);
        } else {
            self.fail_pending_pdf_output("The open PDF has no file path");
        }
    }

    pub(super) fn return_to_paused_compilation(&mut self) {
        if self.compilation_paused && !self.may_run_compilation() {
            self.compile_deadline = None;
            let _ = self.compiler.pause(self.preview_document_revision());
        }
    }

    pub(super) fn pdf_output_status(&self) -> PdfOutputStatus {
        let artifact = if self.source_preview_available() {
            &self.preview
        } else {
            &self.asset_preview
        };
        self.pdf_output_record().pdf_output.status(
            self.pdf_output_key(),
            artifact.content.artifact_key(),
            self.document_workflow
                .pending_export
                .as_ref()
                .is_some_and(|pending| pending.source == self.pdf_output_source()),
        )
    }

    pub(super) fn show_pdf_output_button(
        &mut self,
        ui: &mut egui::Ui,
        frame: Option<&eframe::Frame>,
        shortcuts: &ShortcutBindings,
    ) {
        let status = self.pdf_output_status();
        let palette = theme::palette(ui.ctx());
        let (icon, color) = match status {
            PdfOutputStatus::Unverified => (UiIcon::Save, ui.visuals().text_color()),
            PdfOutputStatus::Saved => (UiIcon::Check, palette.success),
            PdfOutputStatus::Stale => (UiIcon::Save, palette.warning),
            PdfOutputStatus::Building => (UiIcon::Compile, palette.warning),
            PdfOutputStatus::Failed => (UiIcon::Warning, palette.error),
        };
        let response = ui
            .scope(|ui| {
                let widgets = &mut ui.visuals_mut().widgets;
                for visuals in [
                    &mut widgets.inactive,
                    &mut widgets.hovered,
                    &mut widgets.active,
                    &mut widgets.noninteractive,
                ] {
                    visuals.fg_stroke.color = color;
                }
                icons::toolbar_button(
                    ui,
                    self.source_preview_available() && status != PdfOutputStatus::Building,
                    false,
                    icon,
                    "PDF",
                    crate::settings::ToolbarStyle::TextAndIcons,
                    status == PdfOutputStatus::Building,
                )
            })
            .inner;
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe("build.pdf", &response);
        if native_hover_text(
            response,
            shortcut_tooltip("Save PDF", shortcuts, ShortcutAction::Compile),
        )
        .clicked()
        {
            self.compile_pdf(frame);
        }
    }

    pub(super) fn refresh_preview(&mut self, frame: Option<&eframe::Frame>) {
        if self.interactive_preview_requested() {
            self.restart_tinymist_preserving_preview();
        } else {
            // This is the only visible build action for compiler-fed previews.
            // Use the same durable PDF transaction as the build shortcut;
            // background preview refreshes still use private artifacts only.
            self.compile_pdf(frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable as _};

    #[test]
    fn tex_magic_cached_root_pdf_uses_the_root_name_and_keeps_explicit_export_destination() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        let chapter = directory.path().join("chapter.tex");
        let main = directory.path().join("main.tex");
        app.document_mut().replace_loaded_unprojected(
            "% !TeX root = main.tex".into(),
            chapter.clone(),
            DocumentKind::Tex,
            None,
        );
        app.preview.set_requested_backend(PreviewPreference::Pdfium);
        app.accept_tex_build_info(crate::compiler::TexBuildInfo {
            entry: main.clone(),
            engine: crate::tex::settings::BuildEngine::XeLatex,
        });
        let pdf: Arc<[u8]> = crate::pdf::test_pdf().into();
        app.preview.accept_artifact(
            ArtifactKey::unversioned(app.preview_document_revision()),
            pdf.clone(),
        );
        app.preview.status = PreviewStatus::Ready(Duration::ZERO);
        app.compile_deadline = None;
        app.compile_pdf(None);
        assert_eq!(fs::read(main.with_extension("pdf")).unwrap(), pdf.as_ref());
        assert!(!chapter.with_extension("pdf").exists());
        let chosen = directory.path().join("chosen-output.pdf");
        app.finish_pdf_output(chosen.clone(), PdfWriteIntent::Export);
        assert_eq!(fs::read(chosen).unwrap(), pdf.as_ref());
    }

    #[test]
    fn preview_artifact_is_not_a_saved_pdf_and_pdf_button_confirms_the_disk_write() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        let source = directory.path().join("paper.typ");
        app.document_mut().replace_loaded_unprojected(
            "Hello".into(),
            source.clone(),
            DocumentKind::Typst,
            None,
        );
        let pdf: Arc<[u8]> = crate::pdf::test_pdf().into();
        app.preview.accept_artifact(
            ArtifactKey::unversioned(app.preview_document_revision()),
            pdf.clone(),
        );
        app.preview.status = PreviewStatus::Ready(Duration::ZERO);
        app.compile_deadline = None;
        assert_eq!(app.pdf_output_status(), PdfOutputStatus::Unverified);
        assert!(!source.with_extension("pdf").exists());
        if cfg!(any(target_os = "macos", target_os = "windows")) {
            // The PDF export button belongs to the Tinymist toolbar, which only
            // exists where an interactive preview can run.
            let mut harness = Harness::builder()
                .with_size(Vec2::new(1400.0, 80.0))
                .build_ui_state(|ui, app: &mut EditorApp| app.show_toolbar(ui, None), app);
            harness.run_steps(3);
            let button_rect = harness.get_by_label("PDF").rect();
            harness.get_by_label("PDF").click();
            harness.run_steps(3);
            assert_eq!(
                fs::read(source.with_extension("pdf")).unwrap(),
                pdf.as_ref()
            );
            assert_eq!(harness.state().pdf_output_status(), PdfOutputStatus::Saved);
            harness
                .state_mut()
                .document_mut()
                .edit(CCursorRange::default(), |source| source.push('!'));
            harness.run_steps(3);
            assert_eq!(harness.state().pdf_output_status(), PdfOutputStatus::Stale);
            assert_eq!(
                fs::read(source.with_extension("pdf")).unwrap(),
                pdf.as_ref()
            );
            assert_eq!(
                harness.get_by_label("PDF").rect(),
                button_rect,
                "state changes must not move the toolbar"
            );
        } else {
            // Without an interactive preview the same export runs through the
            // compile command instead of a toolbar button.
            app.compile_pdf(None);
            assert_eq!(
                fs::read(source.with_extension("pdf")).unwrap(),
                pdf.as_ref()
            );
            assert_eq!(app.pdf_output_status(), PdfOutputStatus::Saved);
            app.document_mut()
                .edit(CCursorRange::default(), |source| source.push('!'));
            assert_eq!(app.pdf_output_status(), PdfOutputStatus::Stale);
            assert_eq!(
                fs::read(source.with_extension("pdf")).unwrap(),
                pdf.as_ref()
            );
        }
    }

    #[test]
    fn cli_compile_gear_saves_current_pdf_instead_of_only_refreshing_cache() {
        for kind in [DocumentKind::Typst, DocumentKind::Tex] {
            let directory = tempfile::tempdir().unwrap();
            let context = egui::Context::default();
            let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
            let source = directory.path().join(if kind == DocumentKind::Tex {
                "paper.tex"
            } else {
                "paper.typ"
            });
            app.document_mut().replace_loaded_unprojected(
                "Source text".into(),
                source.clone(),
                kind,
                None,
            );
            app.settings.preview_preference = PreviewPreference::Pdfium;
            app.preview.set_requested_backend(PreviewPreference::Pdfium);
            let pdf: Arc<[u8]> = crate::pdf::test_pdf().into();
            app.preview.accept_artifact(
                ArtifactKey::unversioned(app.preview_document_revision()),
                pdf.clone(),
            );
            app.preview.status = PreviewStatus::Ready(Duration::ZERO);
            app.compile_deadline = None;
            let label = app.compile_button_label();
            let mut harness = Harness::builder()
                .with_size(Vec2::new(1600.0, 80.0))
                .build_ui_state(|ui, app: &mut EditorApp| app.show_toolbar(ui, None), app);
            harness.run_steps(3);
            assert!(harness.query_by_label("PDF").is_none());
            harness.get_by_label(label).click();
            harness.run_steps(3);
            assert_eq!(
                fs::read(source.with_extension("pdf")).unwrap(),
                pdf.as_ref(),
                "the {label} gear is the only visible build action, so it must save a PDF",
            );
            assert_eq!(harness.state().pdf_output_status(), PdfOutputStatus::Saved);
        }
    }

    #[test]
    fn paused_cli_compile_gear_queues_a_fresh_pdf_without_resuming_live_updates() {
        for kind in [DocumentKind::Typst, DocumentKind::Tex] {
            let directory = tempfile::tempdir().unwrap();
            let context = egui::Context::default();
            let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
            let source = directory.path().join(if kind == DocumentKind::Tex {
                "paper.tex"
            } else {
                "paper.typ"
            });
            app.document_mut().replace_loaded_unprojected(
                "Unsaved source text".into(),
                source.clone(),
                kind,
                None,
            );
            app.settings.preview_preference = PreviewPreference::Pdfium;
            app.preview.set_requested_backend(PreviewPreference::Pdfium);
            app.compilation_paused = true;
            app.compile_deadline = None;
            let label = app.compile_button_label();
            let mut harness = Harness::builder()
                .with_size(Vec2::new(1600.0, 80.0))
                .build_ui_state(|ui, app: &mut EditorApp| app.show_toolbar(ui, None), app);
            harness.run_steps(3);
            harness.get_by_label(label).click();
            harness.run_steps(3);
            let app = harness.state();
            let pending = app
                .document_workflow
                .pending_export
                .as_ref()
                .expect("a manual build remains available when live preview is paused");
            assert_eq!(pending.path, source.with_extension("pdf"));
            assert!(app.compilation_paused);
            assert!(app.may_run_compilation());
            assert!(
                !source.exists(),
                "the build must use the current unsaved buffer"
            );
        }
    }

    #[test]
    fn toolbar_shows_each_backends_button_set() {
        // Compiler-fed previews (Typst CLI, TeX) pause their watch and compile
        // without a separate export button; Tinymist swaps pause for PDF.
        let interactive_platform = cfg!(any(target_os = "macos", target_os = "windows"));
        let typst_default = PreviewPreference::default();
        for (kind, backend, expect_pause, expect_pdf, label) in [
            (
                DocumentKind::Typst,
                PreviewPreference::Pdfium,
                true,
                false,
                "Typst",
            ),
            (
                DocumentKind::Tex,
                PreviewPreference::Pdfium,
                true,
                false,
                "Tectonic",
            ),
            (
                DocumentKind::Tex,
                PreviewPreference::Interactive,
                true,
                false,
                "Tectonic",
            ),
            (
                DocumentKind::Tex,
                PreviewPreference::InteractivePartial,
                true,
                false,
                "Tectonic",
            ),
            (
                DocumentKind::Typst,
                PreviewPreference::Interactive,
                !interactive_platform,
                interactive_platform,
                if interactive_platform {
                    "Tinymist"
                } else {
                    "Typst"
                },
            ),
            (
                DocumentKind::Typst,
                typst_default,
                !interactive_platform,
                interactive_platform,
                if interactive_platform {
                    "Tinymist"
                } else {
                    "Typst"
                },
            ),
        ] {
            let directory = tempfile::tempdir().unwrap();
            let context = egui::Context::default();
            let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
            app.document_mut().replace_untitled_kind(kind);
            app.settings.preview_preference = backend;
            app.preview.set_requested_backend(backend);
            let mut harness = Harness::builder()
                .with_size(Vec2::new(1600.0, 80.0))
                .build_ui_state(|ui, app: &mut EditorApp| app.show_toolbar(ui, None), app);
            harness.run_steps(3);
            assert_eq!(
                harness.query_by_label("Pause").is_some(),
                expect_pause,
                "{kind:?} with {backend:?}"
            );
            assert_eq!(
                harness.query_by_label("PDF").is_some(),
                expect_pdf,
                "{kind:?} with {backend:?}"
            );
            assert!(
                harness.get_by_label(label).rect().width() > 0.0,
                "{kind:?} with {backend:?} must show {label}"
            );
        }
    }

    #[test]
    fn failed_build_clears_queued_output_and_retry_can_succeed() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        let destination = directory.path().join("paper.pdf");
        app.document_mut().replace_loaded_unprojected(
            "Hello".into(),
            directory.path().join("paper.typ"),
            DocumentKind::Typst,
            None,
        );
        app.finish_pdf_output(destination.clone(), PdfWriteIntent::Compile);
        assert_eq!(app.pdf_output_status(), PdfOutputStatus::Building);
        app.set_compile_error("bad source".into());
        assert_eq!(app.pdf_output_status(), PdfOutputStatus::Failed);
        assert!(app.document_workflow.pending_export.is_none());
        assert!(!destination.exists());
        app.preview.accept_artifact(
            ArtifactKey::unversioned(app.preview_document_revision()),
            crate::pdf::test_pdf().into(),
        );
        app.preview.status = PreviewStatus::Ready(Duration::ZERO);
        app.compile_deadline = None;
        app.finish_pdf_output(destination.clone(), PdfWriteIntent::Compile);
        assert_eq!(app.pdf_output_status(), PdfOutputStatus::Saved);
        assert!(destination.exists());
    }

    #[test]
    fn disabling_tex_builds_settles_the_queued_pdf_output() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        let destination = root.path().join("paper.pdf");
        app.document_mut().replace_loaded_unprojected(
            "Hello".into(),
            root.path().join("paper.tex"),
            DocumentKind::Tex,
            None,
        );
        app.finish_pdf_output(destination.clone(), PdfWriteIntent::Compile);
        assert_eq!(app.pdf_output_status(), PdfOutputStatus::Building);

        let mut settings = app.settings.clone();
        settings.tex.build_enabled = false;
        app.apply_shared_settings(settings, &context);
        app.sync_runtime_settings(&context);

        assert_eq!(app.pdf_output_status(), PdfOutputStatus::Failed);
        assert!(app.document_workflow.pending_export.is_none());
        assert!(
            app.pdf_output_record()
                .pdf_output
                .error(app.pdf_output_key())
                .unwrap()
                .contains("TeX builds are disabled")
        );
        assert!(!destination.exists());
    }

    #[test]
    fn a_new_typst_command_retires_previous_pdf_output_before_rebuilding() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        app.document_mut().replace_loaded_unprojected(
            "Hello".into(),
            root.path().join("paper.typ"),
            DocumentKind::Typst,
            None,
        );
        let key = app.pdf_output_key();
        let artifact = ArtifactKey::unversioned(key.revision);
        app.preview
            .accept_artifact(artifact, crate::pdf::test_pdf().into());
        app.preview.status = PreviewStatus::Ready(Duration::ZERO);
        app.compilation_paused = true;
        app.pdf_output_record_mut().pdf_output.saved(key, artifact);
        assert_eq!(app.pdf_output_status(), PdfOutputStatus::Saved);

        let mut settings = app.settings.clone();
        settings
            .typst
            .command
            .arguments
            .push_str(" --ignore-system-fonts");
        app.apply_shared_settings(settings, &context);
        app.sync_runtime_settings(&context);

        assert_eq!(app.pdf_output_status(), PdfOutputStatus::Stale);
        assert!(app.preview.content.artifact_key().is_none());
        assert!(app.preview.content.pdf().is_some());
    }

    #[test]
    fn a_failed_open_pdf_can_retry_export_without_leaving_a_queued_request() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        let path = root.path().join("report.pdf");
        let destination = root.path().join("copy.pdf");
        app.document_mut().replace_loaded_unprojected(
            String::new(),
            path.clone(),
            DocumentKind::Pdf,
            None,
        );
        let resolve = |app: &mut EditorApp, output| {
            app.accept_asset_result(
                &context,
                crate::asset::AssetResult {
                    token: app.asset_token,
                    output,
                },
            );
        };
        resolve(&mut app, Err("Could not read report.pdf".into()));

        let previous = app.asset_token;
        app.finish_pdf_output(destination.clone(), PdfWriteIntent::Export);
        assert_eq!(app.pdf_output_status(), PdfOutputStatus::Building);
        assert_eq!(app.asset_preview.status, PreviewStatus::Compiling);
        app.accept_asset_result(
            &context,
            crate::asset::AssetResult {
                token: previous,
                output: Err("late error from the previous read".into()),
            },
        );
        assert_eq!(app.pdf_output_status(), PdfOutputStatus::Building);
        resolve(&mut app, Err("report.pdf is still unavailable".into()));
        assert_eq!(app.pdf_output_status(), PdfOutputStatus::Failed);
        assert!(app.document_workflow.pending_export.is_none());
        assert!(!destination.exists());

        let pdf = crate::pdf::test_pdf();
        std::fs::write(path, &pdf).unwrap();
        app.finish_pdf_output(destination.clone(), PdfWriteIntent::Export);
        resolve(
            &mut app,
            Ok(crate::asset::LoadedAsset::Pdf { bytes: pdf.clone() }),
        );
        assert_eq!(app.pdf_output_status(), PdfOutputStatus::Saved);
        assert_eq!(std::fs::read(destination).unwrap(), pdf);
    }
}
