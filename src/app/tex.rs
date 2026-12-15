//! Window-owned TeX service admission and editor transactions.
use super::*;
use crate::tex::{Event, Identity, Provider, RequestKind, Snapshot};

impl EditorApp {
    pub(super) fn update_tex_reference_hover(
        &mut self,
        ui: &mut egui::Ui,
        reference: &crate::editor_data::TexReferenceTarget,
        include_number: bool,
        rect: Rect,
    ) -> bool {
        if !self.tex_reference_index_is_current() {
            return false;
        }
        let source = self.project_index.tex_label_preview(&reference.key);
        let number = (include_number && reference.kind.shows_number())
            .then(|| self.preview.compiled_tex_labels())
            .flatten()
            .and_then(|labels| self.project_index.tex_label_number(labels, &reference.key));
        if source.is_none() && number.is_none() {
            return false;
        }
        let origin = rect.expand(theme::SPACE.tight);
        if native_tooltip_handoff_blocks(ui.ctx(), origin) {
            return true;
        }
        let key = self.document().key();
        let response = ui.interact(
            origin,
            source_editor_id(ui.ctx()).with((
                "tex-reference-hover",
                key.owner,
                key.epoch,
                key.revision,
                reference.range.start,
                reference.range.end,
            )),
            Sense::hover(),
        );
        let overlay_id = native_hover_tooltip_id(ui.ctx());
        let opacity = if self.tooltip_request.is_some() {
            Some(1.0)
        } else {
            hover_opacity(&response, overlay_id.with("semantic-hover-timing"))
        };
        if let Some(opacity) = opacity {
            let detail = match (number, source) {
                (Some(number), source) => {
                    let mut detail = String::from("**");
                    for ch in number.chars() {
                        if "*_[]`<>&!".contains(ch) {
                            detail.push('\\');
                        }
                        detail.push(ch);
                    }
                    detail.push_str("**");
                    if let Some(source) = source {
                        detail.push_str("\n\n");
                        detail.push_str(source);
                    }
                    Arc::from(detail)
                }
                (None, Some(source)) => source.clone(),
                (None, None) => unreachable!("reference has tooltip content"),
            };
            ui.ctx().data_mut(|data| {
                data.insert_temp(
                    overlay_id,
                    HoverTooltipOverlay {
                        origin,
                        anchor: rect.left_bottom(),
                        detail,
                        opacity,
                        kind: crate::app::tooltips::TooltipKind::Markdown,
                    },
                )
            });
        }
        self.clear_editor_hover();
        true
    }

    pub(crate) fn begin_tex_shutdown(&mut self) {
        self.tex_service.begin_shutdown();
    }
    pub(super) fn park_tex_language_services(&mut self) {
        if self.formatting != formatting::State::Idle || self.local_save.is_running() {
            return;
        }
        let Some(key) = self.tex_service.identity().map(|snapshot| snapshot.key) else {
            return;
        };
        self.tex_parked_document = Some(key);
        self.tex_service.begin_shutdown();
        self.embedded_tex = None;
        self.activity.completion = None;
        self.activity.hover = None;
    }

    fn retire_tex_diagnostics(&mut self) {
        self.activity.diagnostics[1..].fill(None);
        if self
            .tex_diagnostics
            .iter()
            .any(|diagnostics| !diagnostics.is_empty())
        {
            self.tex_diagnostics = Default::default();
            self.update_tex_diagnostics();
        }
    }

    pub(super) fn sync_tex(&mut self, context: &egui::Context) {
        let embedded = self.document().config().is_some();
        if self.tabs.is_empty()
            || (self.document().kind() != DocumentKind::Tex && !embedded)
            || self.snapshot_scene.is_some()
            || !self.lifecycle.allows_document_work()
        {
            self.embedded_tex = None;
            self.tex_parked_document = None;
            self.tex_service.stop();
            self.retire_tex_diagnostics();
            return;
        }
        let key = self.document().key();
        if (self.background_activity.is_parked() || self.reading.asleep())
            && self.formatting == formatting::State::Idle
        {
            if self
                .tex_parked_document
                .is_some_and(|previous| !crate::diagnostics::same_document(previous, key))
            {
                self.tex_parked_document = None;
                self.retire_tex_diagnostics();
            }
            return;
        }
        let root = self.project_root();
        if self.tex_service.identity().is_some_and(|s| {
            s.key == key
                && s.root == root
                && s.settings == self.settings.tex
                && s.tools == self.tex_tools
        }) {
            return;
        }
        let same_document = self
            .tex_service
            .identity()
            .map(|snapshot| snapshot.key)
            .or(self.tex_parked_document.take())
            .is_some_and(|previous| crate::diagnostics::same_document(previous, key));
        let path = if embedded {
            root.join(".tiptoptyp")
                .join(format!("embedded-{:?}-{}.tex", key.owner, key.epoch))
        } else {
            self.document().path().clone().unwrap_or_else(|| {
                root.join(".tiptoptyp")
                    .join(format!("untitled-{:?}-{}.tex", key.owner, key.epoch))
            })
        };
        let Ok(uri) = url::Url::from_file_path(path) else {
            return;
        };
        // A new revision makes existing results stale, but they remain useful
        // until a service supplies a replacement. Changing documents or explicitly
        // disabling a provider retires its results.
        if !same_document {
            self.retire_tex_diagnostics();
        }
        let mut retired = false;
        for (index, enabled) in [
            self.settings.tex.texlab_enabled
                && self.settings.tex.diagnostics
                && (!embedded || self.settings.tex.embedded_diagnostics),
            self.settings.tex.lint && (!embedded || self.settings.tex.embedded_diagnostics),
        ]
        .into_iter()
        .enumerate()
        {
            if !enabled {
                self.activity.diagnostics[1 + index] = None;
                if !self.tex_diagnostics[index].is_empty() {
                    self.tex_diagnostics[index].clear();
                    retired = true;
                }
            }
        }
        if retired {
            self.update_tex_diagnostics();
        }
        self.embedded_tex = if embedded {
            self.prepare_editor_source_data();
            Some(self.editor_data.embedded_tex_projection())
        } else {
            None
        };
        self.tex_service.synchronize(
            Snapshot {
                generation: Generation(0),
                key,
                uri: uri.into(),
                source: Arc::from(
                    self.embedded_tex
                        .as_ref()
                        .map_or(self.document().source().as_str(), |projection| {
                            projection.source.as_str()
                        }),
                ),
                root,
                settings: self.settings.tex.clone(),
                tools: self.tex_tools.clone(),
            },
            crate::worker::RepaintTarget::current(context),
        );
    }
    pub(super) fn editor_lsp_identity(&self) -> (Option<Generation>, Option<&str>) {
        if self.document().kind() == DocumentKind::Tex {
            self.tex_service
                .identity()
                .map(|s| (Some(s.generation), Some(s.uri.as_str())))
                .unwrap_or_default()
        } else {
            (
                self.tinymist_sync.generation(),
                self.tinymist_sync.current_uri(),
            )
        }
    }
    pub(super) fn editor_lsp_ready(&self) -> bool {
        if self.document().kind() == DocumentKind::Tex {
            self.settings.tex.texlab_enabled && self.tex_service.ready(crate::tex::Provider::Texlab)
        } else {
            tinymist_language_features_ready(
                self.document().kind(),
                self.preview.connection.is_ready(),
                self.tinymist_sync.current_open(),
            )
        }
    }
    pub(super) fn editor_accepts_reply(
        &self,
        reply: crate::tinymist_sync::ReplyIdentity<'_>,
        key: DocumentKey,
    ) -> bool {
        if self.document().kind() == DocumentKind::Tex {
            reply.version == revision_as_i32(key.revision)
                && self.tex_service.accepts(
                    &Identity {
                        generation: reply.generation,
                        key: reply.key,
                        uri: reply.uri.into(),
                    },
                    key,
                )
        } else {
            self.tinymist_sync.accepts_reply(reply, key)
        }
    }
    pub(super) fn receive_tex_events(&mut self, context: &egui::Context) {
        if !self.history_run.deferring(self.document().key())
            || self.formatting != formatting::State::Idle
        {
            self.sync_tex(context);
        }
        while let Some(event) = self.tex_service.try_recv() {
            if !self
                .tex_service
                .accepts(event.identity(), self.document().key())
            {
                continue;
            }
            match event {
                Event::Ready { .. } => {
                    let key = self.document().key();
                    let ready = self.settings.tex.formatter
                        != crate::tex::settings::Formatter::Badness
                        || self.tex_service.ready(crate::tex::Provider::Badness);
                    if self.formatting.take_ready_saved_document(key, ready) {
                        self.request_format_after_manual_save();
                    }
                }
                Event::Failed {
                    provider, message, ..
                } => {
                    if provider == Provider::Texlab {
                        self.activity.completion = None;
                        self.activity.hover = None;
                    }
                    if provider == Provider::Badness
                        && self.settings.tex.formatter == crate::tex::settings::Formatter::Badness
                        && self.formatting.request_key().is_some()
                    {
                        self.formatting.cancel();
                        self.activity.format_error = Some(message.clone());
                    }
                    // A provider failure is not a successful empty diagnostic response.
                    // Keep its last results while the activity panel reports the failure.
                    self.notice = Some(Notice {
                        message,
                        kind: NoticeKind::Error,
                    });
                }
                Event::Diagnostics {
                    provider,
                    diagnostics,
                    ..
                } => {
                    let diagnostics = if let Some(projection) = &self.embedded_tex {
                        diagnostics
                            .into_iter()
                            .filter_map(|mut diagnostic| {
                                if !self.settings.tex.embedded_diagnostics {
                                    return None;
                                }
                                diagnostic.range = projection
                                    .map_range(self.document().source(), &diagnostic.range)?;
                                Some(diagnostic)
                            })
                            .collect()
                    } else {
                        diagnostics
                    };
                    self.activity.diagnostics[1 + provider_index(provider)] =
                        Some(self.document().key());
                    let locations =
                        crate::tex::diagnostic_locations(self.document().source(), &diagnostics);
                    self.tex_diagnostics[provider_index(provider)] = diagnostics
                        .into_iter()
                        .zip(locations)
                        .map(|(d, location)| {
                            let mut diagnostic = tinymist_diagnostic(
                                d,
                                self.document()
                                    .path()
                                    .as_ref()
                                    .map_or(DiagnosticSource::Main, |p| {
                                        DiagnosticSource::File(p.clone())
                                    }),
                            );
                            diagnostic.location = location;
                            diagnostic.provider = Some(provider.label().into());
                            diagnostic
                        })
                        .collect();
                    self.update_tex_diagnostics();
                }
                Event::Formatted { request, edits } => {
                    let RequestKind::Format { token } = request.kind else {
                        continue;
                    };
                    if self.embedded_tex.is_some() {
                        self.receive_embedded_format(context, request.identity.key, token, edits);
                    } else {
                        self.receive_formatted_document(
                            context,
                            request.identity.generation,
                            &request.identity.uri,
                            revision_as_i32(request.identity.key.revision),
                            token,
                            edits,
                        );
                    }
                }
                Event::Completed {
                    request,
                    is_incomplete,
                    items,
                } => {
                    let RequestKind::Completion { token, .. } = request.kind else {
                        continue;
                    };
                    self.receive_editor_completions(
                        EditorCompletionResponse {
                            generation: request.identity.generation,
                            uri: request.identity.uri,
                            version: revision_as_i32(request.identity.key.revision),
                            request_token: token,
                            is_incomplete,
                            items,
                        },
                        context,
                    );
                }
                Event::Hovered { request, contents } => {
                    let RequestKind::Hover { token, .. } = request.kind else {
                        continue;
                    };
                    if self.activity.hover == Some(token) {
                        self.activity.hover = None;
                    }
                    if let Some(hover) = &mut self.editor_hover
                        && hover.key == request.identity.key
                        && hover.accepts_response(
                            &request.identity.uri,
                            revision_as_i32(request.identity.key.revision),
                            token,
                        )
                    {
                        hover.complete_response(
                            &request.identity.uri,
                            revision_as_i32(request.identity.key.revision),
                            token,
                            contents.map(Arc::from),
                        );
                    }
                }
                Event::RequestFailed { request, message } => {
                    if let RequestKind::Format { token } = request.kind {
                        // The loop already validated the TeX service's exact
                        // identity, including for embedded TeX in a Typst tab.
                        self.finish_formatting_failure(request.identity.key, token, message);
                        continue;
                    }
                    match request.kind {
                        RequestKind::Hover { token, .. } if self.activity.hover == Some(token) => {
                            self.activity.hover = None;
                            if let Some(hover) = &mut self.editor_hover
                                && hover.accepts_response(
                                    &request.identity.uri,
                                    revision_as_i32(request.identity.key.revision),
                                    token,
                                )
                            {
                                hover.phase = HoverPhase::Unavailable;
                            }
                            self.activity.intelligence_error = Some(message.clone());
                        }
                        RequestKind::Completion { token, .. }
                            if self.activity.completion == Some(token) =>
                        {
                            self.activity.completion = None;
                            self.activity.intelligence_error = Some(message.clone());
                        }
                        _ => {}
                    }
                    if matches!(request.kind, RequestKind::Completion { .. }) {
                        self.editor_completion = None;
                    }
                    self.notice = Some(Notice {
                        message,
                        kind: NoticeKind::Error,
                    });
                }
            }
        }
        let key = self.document().key();
        if let Some((waiting, intent)) = self.formatting.tex_provider() {
            if key != waiting {
                self.formatting.cancel();
            } else if self
                .tex_service
                .identity()
                .is_some_and(|snapshot| snapshot.key == key)
                && !self.waiting_for_badness()
            {
                self.formatting.cancel();
                self.request_tex_format(intent);
            }
        }
        let ready = (self.document().kind() == DocumentKind::Tex || self.embedded_tex.is_some())
            && self.tex_service.identity().is_some_and(|s| s.key == key)
            && match self.settings.tex.formatter {
                crate::tex::settings::Formatter::Badness => {
                    self.tex_service.ready(crate::tex::Provider::Badness)
                }
                crate::tex::settings::Formatter::TexFmt => self.tex_tools.tex_fmt.is_available(),
                crate::tex::settings::Formatter::Disabled => true,
            };
        if self.formatting.take_ready_saved_document(key, ready) {
            self.request_format_after_manual_save();
        }
    }
    pub(super) fn update_tex_diagnostics(&mut self) {
        let mut diagnostics = self
            .preview
            .tinymist_diagnostics
            .iter()
            .chain(self.tex_diagnostics.iter().flatten())
            .chain(self.writing.diagnostics.iter())
            .chain(self.ltex.diagnostics.iter())
            .chain(self.bibliography.diagnostics.iter())
            .filter(|diagnostic| {
                diagnostic_code(diagnostic).is_none_or(|code| {
                    !self
                        .settings
                        .tex
                        .ignores_diagnostic_code(diagnostic.provider.as_deref(), &code)
                })
            })
            .cloned()
            .collect();
        normalize_diagnostics(&mut diagnostics);
        self.preview.editor_diagnostics = diagnostics;
        self.mark_diagnostics_changed();
    }
    fn receive_embedded_format(
        &mut self,
        context: &egui::Context,
        key: DocumentKey,
        request_token: u64,
        edits: Vec<LspTextEdit>,
    ) {
        if self.formatting.request_key_for(request_token) != Some(key)
            || self.document().key() != key
        {
            return;
        }
        let intent = self
            .formatting
            .complete(key, request_token)
            .expect("admitted embedded format");
        if self.source_edit_blocked() {
            return;
        }
        let cursor = self.formatting_cursor(context);
        let result = (|| {
            let projection = self.embedded_tex.as_ref().ok_or("Math source changed")?;
            let edits =
                crate::tex::whitespace::apply(&projection.source, &edits, &self.settings.tex)?;
            let formatted = tiptoptyp_core::text::apply_text_edits(
                &projection.source,
                &edits,
                [tiptoptyp_core::text::ScalarOffset::new(0); 2],
            )?;
            let edits = projection.formatted_edits(self.document().source(), &formatted.text)?;
            let edits = super::format_regions::protect(
                self.document().source(),
                self.document().kind(),
                &self.settings.comment_controls,
                &edits,
            )?;
            tiptoptyp_core::text::apply_formatting_edits(
                self.document().source(),
                &edits,
                [cursor.primary.index.0, cursor.secondary.index.0].map(ScalarOffset::new),
            )
        })();
        match result {
            Ok(applied) => self.commit_formatted_document(context, intent, cursor, applied),
            Err(error) => {
                self.activity.format_error = Some(error.clone());
                self.show_file_error(error);
            }
        }
    }

    fn waiting_for_badness(&self) -> bool {
        self.settings.tex.formatter == crate::tex::settings::Formatter::Badness
            && self.tex_tools.badness.is_available()
            && !self.tex_service.ready(Provider::Badness)
            && self.tex_service.error(Provider::Badness).is_none()
    }

    pub(super) fn request_tex_format(&mut self, intent: formatting::Intent) {
        if self.source_edit_blocked() {
            return;
        }
        self.activity.format_error = None;
        let key = self.document().key();
        let synchronized = self
            .tex_service
            .identity()
            .is_some_and(|snapshot| snapshot.key == key);
        // A save receipt may arrive while the provider is parked. A command
        // issued just after refocus can also precede Badness's ready event.
        if self.waiting_for_badness() && synchronized
            || self
                .tex_parked_document
                .is_some_and(|previous| crate::diagnostics::same_document(previous, key))
        {
            self.formatting = formatting::State::WaitingForTexProvider { key, intent };
            self.report_formatting(intent, NoticeKind::Info, "Waiting for the TeX formatter…");
            return;
        }
        // Refuse to format an out-of-date service snapshot.
        if !synchronized {
            self.report_formatting(
                intent,
                NoticeKind::Info,
                "TeX source is still synchronizing. Try formatting again.",
            );
            return;
        }
        let token = self.formatting.request(key, intent);
        match self.tex_service.request(RequestKind::Format { token }) {
            Ok(()) => {
                self.report_formatting(
                    intent,
                    NoticeKind::Info,
                    format!("Formatting with {}…", self.settings.tex.formatter.label()),
                );
            }
            Err(message) => {
                self.activity.format_error = Some(message.clone());
                self.formatting.complete(key, token);
                self.report_formatting(intent, NoticeKind::Error, message);
            }
        }
    }
}
fn provider_index(provider: Provider) -> usize {
    match provider {
        Provider::Texlab => 0,
        Provider::Badness => 1,
    }
}

#[cfg(test)]
mod formatting_region_tests {
    use super::*;

    #[test]
    fn parking_tectools_preserves_diagnostics_and_the_active_format() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        app.snapshot_scene = None;
        app.lifecycle = DocumentLifecycle::Active;
        app.settings.tex.texlab_enabled = false;
        app.settings.tex.lint = false;
        app.settings.tex.formatter = crate::tex::settings::Formatter::Disabled;
        app.document_mut().replace_loaded_unprojected(
            "Current source".into(),
            directory.path().join("main.tex"),
            DocumentKind::Tex,
            None,
        );
        app.sync_tex(&context);
        let key = app.document().key();
        app.tex_diagnostics[0].push(Diagnostic {
            correction: None,
            provider: Some("TexLab".into()),
            severity: DiagnosticSeverity::Warning,
            source: DiagnosticSource::Main,
            location: None,
            message: "Published diagnostic".into(),
            details: Vec::new(),
        });
        app.activity.diagnostics[1] = Some(key);
        app.update_tex_diagnostics();
        let visible = app.preview.editor_diagnostics.clone();
        app.formatting.request(key, formatting::Intent::Save);

        app.park_tex_language_services();
        assert!(app.tex_service.identity().is_some());
        assert_eq!(app.formatting.request_key(), Some(key));
        app.formatting.cancel();

        app.park_tex_language_services();
        assert!(app.tex_service.identity().is_none());
        assert_eq!(app.tex_parked_document, Some(key));
        assert_eq!(app.preview.editor_diagnostics, visible);
        assert_eq!(app.activity.diagnostics[1], Some(key));

        app.request_tex_format(formatting::Intent::Edit);
        assert_eq!(
            app.formatting.tex_provider(),
            Some((key, formatting::Intent::Edit))
        );
        app.formatting.cancel();

        // The resumed checker may retain the old publication only for its
        // exact document, even when another document replaces it while idle.
        app.document_mut().replace_loaded_unprojected(
            "Different source".into(),
            directory.path().join("other.tex"),
            DocumentKind::Tex,
            None,
        );
        app.sync_tex(&context);
        assert!(app.tex_parked_document.is_none());
        assert!(app.tex_diagnostics[0].is_empty());
        assert!(app.preview.editor_diagnostics.is_empty());
        assert_eq!(app.activity.diagnostics[1], None);
    }

    #[test]
    fn embedded_math_replies_preserve_disabled_payloads_and_apply_enabled_payloads_once() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let source = "//fmt: off\n$\\alpha+ x$\n//fmt: on\n$\\beta+ y$\n";
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        app.settings.auto_save = false;
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            directory.path().join("main.typ"),
            DocumentKind::Typst,
            None,
        );
        app.document_mut().set_history_reset(false);
        let projection = crate::embedded_tex::Projection::new(source);
        let formatted = projection
            .source
            .replace("\\alpha+ x", "\\alpha + x")
            .replace("\\beta+ y", "\\beta + y");
        let edit = LspTextEdit {
            range: LspRange {
                start: LspPosition::new(0, 0),
                end: lsp_position_at_scalar(
                    &projection.source,
                    ScalarOffset::new(projection.source.chars().count()),
                ),
            },
            new_text: formatted,
        };
        app.embedded_tex = Some(projection);
        let key = app.document().key();
        app.formatting.request(key, formatting::Intent::Edit);
        app.receive_embedded_format(
            &context,
            key,
            app.formatting.request_token().unwrap_or(0),
            vec![edit.clone()],
        );
        assert_eq!(
            app.document().source(),
            &source.replace("\\beta+ y", "\\beta + y")
        );
        assert!(app.local_save.pending().is_none());
        let current = app.document().key();
        app.formatting.request(key, formatting::Intent::Edit);
        app.receive_embedded_format(
            &context,
            key,
            app.formatting.request_token().unwrap_or(0),
            vec![edit],
        );
        assert_eq!(app.document().key(), current);
        app.document_mut()
            .history_step(false, CCursorRange::default())
            .unwrap();
        assert_eq!(app.document().source(), source);
    }
}
