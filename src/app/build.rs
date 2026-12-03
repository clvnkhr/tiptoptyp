//! Canonical-source to build-service adapter; compiler formats stay in engine modules.
use super::*;
use crate::{
    compiler::{
        CompileEvent, CompileInput, CompileRequest, EngineConfig, TexOptions, TypstOptions,
    },
    language_support::BuildEngineKind,
};

impl EditorApp {
    pub(super) fn configured_build_engine(&self, engine: BuildEngineKind) -> EngineConfig {
        match engine {
            BuildEngineKind::Typst | BuildEngineKind::Markdown => {
                let typst = TypstOptions {
                    command: self.typst_tool.command.clone().into(),
                    executable: self.typst_tool.program.clone(),
                    font_paths: self.font_catalog.workspace_directories().to_vec(),
                };
                if engine == BuildEngineKind::Markdown {
                    EngineConfig::Markdown {
                        typst,
                        preamble: Arc::from(self.settings.markdown_preamble.as_str()),
                    }
                } else {
                    EngineConfig::Typst(typst)
                }
            }
            BuildEngineKind::Tex => {
                let mut options = TexOptions::configured(&self.settings.tex, &self.tex_tools);
                options.magic = Some(Arc::new(crate::compiler::TexMagicContext {
                    settings: self.settings.tex.clone(),
                    tools: self.tex_tools.clone(),
                    overlays: self.tex_magic_overlays(),
                }));
                EngineConfig::Tex(options)
            }
        }
    }
    pub(super) fn request_compile(&mut self) {
        self.compile_deadline = None;
        if !self.preview_processing_enabled() || !self.may_run_compilation() {
            return;
        }
        let preview_path = self.preview_document_path();
        let source = match self.preview_document_source() {
            Ok(source) => source,
            Err(error) => {
                self.set_compile_error(error);
                return;
            }
        };
        let source_dir = self.preview_source_directory();
        let display_name = preview_path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled.typ".to_owned());
        let Some(engine) = self.preview_language_support().build else {
            return;
        };
        let Some(language) = self.preview_document_kind().typesetting_language() else {
            return;
        };
        if engine == BuildEngineKind::Tex && !self.settings.tex.build_enabled {
            self.set_compile_error("TeX builds are disabled in Settings".into());
            return;
        }
        let mut engine = self.configured_build_engine(engine);
        // The diff wizard explicitly compiles its generated document with the
        // selected compiler; inherited root comments must not redirect it.
        if self
            .document_workflow
            .pending_export
            .as_ref()
            .is_some_and(|pending| pending.intent == PdfWriteIntent::CompileNew)
            && let EngineConfig::Tex(options) = &mut engine
        {
            options.magic = None;
        }
        self.tex_magic.build = None;
        self.capture_tex_dependencies(
            matches!(&engine, EngineConfig::Tex(options) if options.magic.is_some()),
        );
        let request = CompileRequest {
            revision: self.preview_document_revision(),
            input: CompileInput {
                language,
                source,
                project_root: self.tab_preview_root().to_owned(),
                source_dir,
                display_name,
            },
            engine,
        };

        let tab = self.pdf_output_source().tab;
        let tex_document = if matches!(request.engine, EngineConfig::Tex(_)) && tab.is_some() {
            let record = self.tabs.pdf_record_mut(tab);
            Some(
                &*record
                    .tex_compile_document
                    .get_or_insert_with(|| self.compiler.track_tex_document()),
            )
        } else {
            None
        };
        match self.compiler.request_with_document(request, tex_document) {
            Ok(()) => {
                self.activity.build = crate::activity::Activity::Running;
                self.preview.status = PreviewStatus::Compiling;
            }
            Err(error) => self.set_compile_error(error),
        }
    }

    pub(super) fn preview_source_directory(&self) -> PathBuf {
        if self.tab_preview_document().is_some_and(|document| {
            LanguageSupport::for_document(document.kind())
                .build
                .is_some()
                && document.path().is_none()
        }) {
            return self.tab_preview_root().into();
        }
        if self.current_is_preview_document() && self.document().path().is_none() {
            // The preview path is only a virtual identity for an untitled
            // document. Relative imports and private mirrors need a real root.
            self.current_directory()
                .unwrap_or_else(|| self.project_root())
        } else {
            self.preview_document_path()
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| self.project_root())
        }
    }

    pub(super) fn tick_compile(&mut self, context: &egui::Context) {
        if !self.preview_processing_enabled() || !self.may_run_compilation() {
            self.compile_deadline = None;
            return;
        }
        let Some(deadline) = self.compile_deadline else {
            return;
        };
        let now = Instant::now();
        if deadline <= now {
            self.request_compile();
        } else {
            context.request_repaint_after(deadline - now);
        }
    }

    pub(super) fn receive_compile_results(&mut self) {
        let _span = crate::performance::span("compile.receive");
        while let Some(result) = self.compiler.try_recv() {
            if !self.compiler.is_latest(&result)
                || !self.preview_processing_enabled()
                || !self.may_run_compilation()
                || result.revision != self.preview_document_revision()
            {
                continue;
            }

            if self.reject_stale_tex_dependencies() {
                continue;
            }

            match result.event {
                CompileEvent::TexResolved(info) => self.accept_tex_build_info(info),
                CompileEvent::Started => {
                    // Keep the previous artifact and pages until their
                    // independently versioned replacements arrive.
                    self.preview.status = PreviewStatus::Compiling;
                }
                CompileEvent::Failed(report) => self.set_compile_failure(report),
                CompileEvent::Artifact(artifact) => {
                    self.synctex.artifact =
                        artifact.synctex.map(|map| super::synctex::VersionedMap {
                            path: self.preview_document_path(),
                            key: artifact.key,
                            map,
                            pdf: artifact.pdf.clone(),
                        });
                    self.preview.accept_compiler_artifact(
                        artifact.key,
                        artifact.pdf,
                        artifact.tex_labels,
                    );
                    self.set_diagnostics(artifact.diagnostics);
                    self.activity.build = crate::activity::Activity::Idle;
                    self.preview.status = PreviewStatus::Ready(result.elapsed);
                    self.complete_pending_export();
                    self.follow_tex_edit_after_compile();
                }
            }
        }
    }

    fn follow_tex_edit_after_compile(&mut self) {
        if self.settings.tex_preview_follow_edits
            && self.preview_visible()
            && self.tex_tools.synctex.is_some()
            && self.current_is_preview_document()
            && self.document().kind() == DocumentKind::Tex
            && let Some(caret) = &self.last_editor_caret
            && caret.key == self.document().key()
        {
            self.jump_source_to_preview_with_mode(caret.char_index, true);
        }
    }

    pub(super) fn set_compile_error(&mut self, error: String) {
        self.set_compile_failure(DiagnosticReport::error(error));
    }

    pub(super) fn set_compile_failure(&mut self, report: DiagnosticReport) {
        let summary = crate::diagnostics::build_error_summary(&report.diagnostics);
        if self.document_workflow.pending_export.take().is_some() {
            let key = self.pdf_output_key();
            self.pdf_output_record_mut()
                .pdf_output
                .failed(key, summary.clone());
            self.notice = Some(Notice {
                message: format!("PDF creation failed: {summary}"),
                kind: NoticeKind::Error,
            });
        }
        self.activity.build = crate::activity::Activity::Failed(summary);
        self.preview.content.invalidate();
        self.preview.status = PreviewStatus::Error;
        self.set_diagnostics(report);
    }

    pub(super) fn set_diagnostics(&mut self, report: DiagnosticReport) {
        let DiagnosticReport {
            raw,
            mut diagnostics,
        } = report;
        if self.document().config().is_some()
            && let Ok(snapshot) = self.document().canonical_snapshot()
        {
            for diagnostic in &mut diagnostics {
                if self.diagnostic_targets_current_document(diagnostic) {
                    diagnostic.location = diagnostic.location.and_then(|location| {
                        let cursor = char_index_at_line_column(
                            snapshot.source(),
                            location.line,
                            location.column,
                        );
                        let cursor = snapshot.editor_scalar_cursor(ScalarOffset::new(cursor))?;
                        let (line, column) =
                            line_column_at_char(snapshot.editor_source(), cursor.get());
                        Some(crate::diagnostics::DiagnosticLocation { line, column })
                    });
                }
            }
        }
        self.preview.set_diagnostics(raw, diagnostics);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiled_tex_labels_are_available_only_with_the_owner_artifact() {
        use crate::tex::labels::{AuxRecord, CompiledLabels, aux_record};
        let mut preview = PreviewController::new(false, crate::settings::PreviewPreference::Pdfium);
        let mut labels = CompiledLabels::default();
        let Some(AuxRecord::Label(key, label)) = aux_record(r"\newlabel{known}{{3.12}{1}}") else {
            panic!("fixture should be a label");
        };
        labels.record(key, label);
        let key = ArtifactKey {
            revision: 3,
            generation: 5,
        };
        preview.accept_compiler_artifact(
            key,
            Arc::from(b"tex PDF".as_slice()),
            Some(Arc::new(labels)),
        );
        preview.clear_for_document(4, true); // Switching source tabs preserves the pinned PDF.
        assert_eq!(
            preview
                .compiled_tex_labels()
                .unwrap()
                .get("known")
                .unwrap()
                .number,
            "3.12"
        );
        preview.content.invalidate();
        assert!(preview.compiled_tex_labels().is_none());
        preview.accept_compiler_artifact(
            ArtifactKey {
                revision: 4,
                generation: 6,
            },
            Arc::from(b"next PDF".as_slice()),
            None,
        );
        assert!(preview.compiled_tex_labels().is_none());
    }

    fn tex_app(context: &egui::Context, root: &Path) -> EditorApp {
        let mut app = EditorApp::dormant_for_tests(context, root.into());
        app.document_mut().replace_loaded_unprojected(
            "first line\nsecond line".into(),
            root.join("main.tex"),
            DocumentKind::Tex,
            None,
        );
        app.view_mode = ViewMode::Split;
        app.tex_tools.synctex = Some(root.join("synctex"));
        app.last_editor_caret = Some(EditorCaretState {
            key: app.document().key(),
            char_index: 15,
            rect: Rect::NOTHING,
        });
        assert!(app.current_is_preview_document());
        assert!(app.preview_visible());
        app
    }

    #[test]
    fn tex_recompile_preserves_scroll_by_default_and_manual_synctex_still_works() {
        let context = egui::Context::default();
        let root = tempfile::tempdir().unwrap();
        let mut app = tex_app(&context, root.path());
        assert!(
            app.settings.preview_follow_edits,
            "Typst keeps its separate default"
        );
        app.follow_tex_edit_after_compile();
        assert_eq!(app.synctex.activity(), crate::activity::Activity::Idle);

        app.jump_source_to_preview(15);
        assert!(matches!(
            app.synctex.activity(),
            crate::activity::Activity::Pending(_)
        ));
    }

    #[test]
    fn tex_recompile_follows_only_when_its_own_setting_is_enabled() {
        let context = egui::Context::default();
        let root = tempfile::tempdir().unwrap();
        let mut app = tex_app(&context, root.path());
        app.settings.preview_follow_edits = false;
        app.settings.tex_preview_follow_edits = true;
        app.follow_tex_edit_after_compile();
        assert!(matches!(
            app.synctex.activity(),
            crate::activity::Activity::Pending(_)
        ));
    }

    #[test]
    fn tex_follow_does_not_reveal_a_hidden_preview_or_stale_caret() {
        let context = egui::Context::default();
        let root = tempfile::tempdir().unwrap();
        for hide_preview in [true, false] {
            let mut app = tex_app(&context, root.path());
            app.settings.tex_preview_follow_edits = true;
            if hide_preview {
                app.view_mode = ViewMode::Code;
            } else {
                app.document_mut()
                    .edit(CCursorRange::default(), |source| source.push('!'));
            }
            app.follow_tex_edit_after_compile();
            assert_eq!(app.synctex.activity(), crate::activity::Activity::Idle);
        }
    }
}
