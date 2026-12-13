//! Settings and appearance controls.
use super::settings_controls::{fallback_notice, show_typst_override_editor};
use super::*;

impl EditorApp {
    fn settings_window_visible(&self) -> bool {
        self.settings_visible
            && self.document_workflow.modal().is_none()
            && self.rename_dialog.is_none()
    }

    pub(crate) fn settings_collects_spelling_words(&self) -> bool {
        self.settings_window_visible()
            && self.settings_window.lock().unwrap().shows_spelling_words()
    }

    pub(crate) fn update_settings_spelling_words(
        &self,
        sources: Vec<(DocumentKey, u64, u64)>,
        collect: impl FnOnce() -> Arc<[String]>,
    ) -> bool {
        self.settings_window
            .lock()
            .unwrap()
            .update_spelling_words(sources, collect)
    }

    pub(super) fn consume_settings_actions(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let close = if self.settings_window.lock().unwrap().has_actions() {
            let original = self.settings_snapshot();
            let mut edited = original.clone();
            let (actions, close) = self
                .settings_window
                .lock()
                .unwrap()
                .take_actions(&mut edited);
            if edited != original {
                self.queue_settings(edited, context);
            }
            self.apply_settings_actions(actions, context, frame);
            close
        } else {
            false
        };
        if close {
            self.settings_visible = false;
            crate::window_host::return_from_closed_window(
                context,
                scoped_child_viewport_id(context, "tiptoptyp-settings"),
            );
        }
    }

    pub(super) fn show_settings_window(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        // App-wide preferences have one stable native owner, including when
        // the root document is closed. Secondary documents never create one.
        if !self.window_host.is_root() {
            return;
        }
        use super::{settings_panel::SettingsStatus, settings_window::SettingsWindowInput};
        self.consume_settings_actions(context, frame);
        // The dormant host's surface must survive the first resumed frame,
        // including modal dialogs. Hiding is safe; destroying its current CGL
        // view before eframe switches surfaces is not.
        let retain = self.retain_settings_viewport || !self.lifecycle.allows_document_work();
        let visible = self.settings_window_visible();
        if !visible && !retain {
            self.settings_window.lock().unwrap().suspend();
            ChildViewHost::close(context, "tiptoptyp-settings");
            return;
        }
        if !visible
            && retain
            && SettingsWindow::retain_hidden(&self.settings_window, context, &self.captures)
        {
            return;
        }
        let appearance = self
            .imported_theme
            .as_ref()
            .map_or(context.theme(), |theme| {
                if theme.dark_mode {
                    egui::Theme::Dark
                } else {
                    egui::Theme::Light
                }
            });
        let preview_document = self.preview_document_kind();
        let document = self.document().kind();
        let capabilities = self
            .capabilities
            .snapshot(crate::capabilities::CapabilityInputs {
                document,
                preview_document,
                build_requirement: crate::capabilities::build_requirement(
                    preview_document,
                    &self.typst_tool,
                    &self.settings.tex,
                    &self.tex_tools.tectonic,
                    self.tex_tools
                        .distribution(self.settings.tex.build_engine)
                        .is_some(),
                    self.tex_tools.latexmk.is_some(),
                ),
                editor_tool: if document == DocumentKind::Tex {
                    self.tex_tools.texlab.clone()
                } else {
                    self.tinymist_tool.clone()
                },
                interactive_tool: self.tinymist_tool.clone(),
                lsp: if document == DocumentKind::Tex {
                    if !self.settings.tex.texlab_enabled {
                        ServiceState::Disabled("TexLab is disabled".into())
                    } else if let Some(error) = self.tex_service.error(crate::tex::Provider::Texlab)
                    {
                        ServiceState::Failed(error.to_owned())
                    } else if self.tex_service.ready(crate::tex::Provider::Texlab) {
                        ServiceState::Ready("TexLab is ready".into())
                    } else {
                        ServiceState::Starting("Starting TexLab".into())
                    }
                } else {
                    self.preview.tinymist_state.clone()
                },
                interactive_preview: self.preview.webview_state.clone(),
                pdf_generation: self.compiler_service_state(),
                pdf_rendering: self.pdf_renderer_service_state(),
                interactive_preview_supported: cfg!(any(
                    target_os = "macos",
                    target_os = "windows"
                )),
            });
        let preview_status = self.preview_status_snapshot();
        // A closed macOS document leaves a clean Typst placeholder in the
        // retained process host, but no tab or preview. Settings must still
        // be constructible there (including its initially hidden surface).
        let backend_label = if self.tabs.is_empty() {
            "No document"
        } else if self.source_preview_available() {
            preview_status.backend_label()
        } else {
            match self.document().kind() {
                DocumentKind::Pdf => "PDFium",
                DocumentKind::Image => "Image",
                DocumentKind::Tex | DocumentKind::Text => "Text editor",
                DocumentKind::Typst | DocumentKind::Markdown => preview_status.backend_label(),
            }
        };
        let preview_failure = preview_status.failure_reason();
        let requested_backend = preview_status.requested_backend;
        let interactive_active = preview_status.native_ready;
        let resource_status = crate::resource_repair::status();
        let (settings, spelling_words) = {
            let window = self.settings_window.lock().unwrap();
            let settings = self.pending_settings.as_ref().unwrap_or(&self.settings);
            (
                window.settings_snapshot(settings),
                window.spelling_words.clone(),
            )
        };
        let input = SettingsWindowInput {
            visible,
            retain_when_closed: retain,
            settings,
            theme_override: self.theme_override.clone(),
            snapshot_scene: self.snapshot_scene,
            font_catalog_revision: self.font_catalog_revision,
            font_catalog_scanning: self.font_catalog_scan.is_running(),
            font_configuration: self.font_configuration.clone(),
            typst_tool: self.typst_tool.clone(),
            tinymist_tool: self.tinymist_tool.clone(),
            tex_tools: self.tex_tools.clone(),
            project_root: self.project_root(),
            appearance,
            style: context.style_of(appearance),
        };
        SettingsWindow::show(
            &self.settings_window,
            context,
            &self.captures,
            input,
            SettingsStatus {
                spelling_words,
                backend_label,
                preview_failure,
                requested_backend,
                interactive_active,
                capabilities,
                resource_repair_component: resource_status.component,
                resource_repair_busy: resource_status.busy,
                resource_repair_status: resource_status.message,
            },
            &self.font_catalog,
        );
    }

    pub(super) fn show_snippet_editor_window(&mut self, context: &egui::Context) {
        if !self.window_host.is_root() {
            return;
        }
        use super::snippet_window::{SALT, SnippetWindow, SnippetWindowInput};
        if self.snippet_window.lock().unwrap().has_actions() {
            let original = self.settings_snapshot();
            let mut edited = original.clone();
            let close = self
                .snippet_window
                .lock()
                .unwrap()
                .take_actions(&mut edited);
            if edited != original {
                self.queue_settings(edited, context);
            }
            if close {
                self.snippets_visible = false;
                crate::window_host::return_from_closed_window(
                    context,
                    scoped_child_viewport_id(context, SALT),
                );
            }
        }
        let visible = self.snippets_visible
            && self.document_workflow.modal().is_none()
            && self.rename_dialog.is_none();
        if !visible {
            if !SnippetWindow::retain_hidden(&self.snippet_window, context, &self.captures) {
                self.snippet_window.lock().unwrap().suspend();
                ChildViewHost::close(context, SALT);
            }
            return;
        }
        let appearance = self
            .imported_theme
            .as_ref()
            .map_or(context.theme(), |theme| {
                if theme.dark_mode {
                    egui::Theme::Dark
                } else {
                    egui::Theme::Light
                }
            });
        SnippetWindow::show(
            &self.snippet_window,
            context,
            &self.captures,
            SnippetWindowInput {
                visible,
                settings: self.settings_snapshot(),
                appearance,
                style: context.style_of(appearance),
            },
        );
    }

    pub(super) fn show_shortcut_editor_window(&mut self, context: &egui::Context) {
        if !self.shortcut_editor_visible
            || self.document_workflow.modal().is_some()
            || self.rename_dialog.is_some()
        {
            return;
        }

        let appearance = context.theme();
        let style = context.style_of(appearance);
        let captures = self.captures.clone();
        let mut close_requested = false;
        let mut editor_action = None;
        // The editor owns its own native viewport so shortcut capture and
        // text editing cannot be trapped inside the Settings surface.
        let spec = ChildViewSpec::persistent(
            "tiptoptyp-shortcuts",
            "tiptoptyp Keyboard shortcuts",
            [620.0, 540.0],
            [440.0, 300.0],
            "shortcuts",
        );
        ChildViewHost::show(context, &captures, spec, appearance, &style, |ui, input| {
            close_requested |= input.close_requested;
            if ui.ctx().input(|input| input.viewport().fullscreen) == Some(true) {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            ui.painter()
                .rect_filled(ui.max_rect(), 0.0, ui.visuals().panel_fill);
            let title_rect = Rect::from_min_size(
                ui.max_rect().min,
                egui::vec2(ui.max_rect().width(), METRICS.chrome.toolbar_height),
            );
            let drag = ui.interact(
                title_rect,
                ui.id().with("shortcut-window-drag"),
                Sense::drag(),
            );
            if drag.drag_started() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            egui::Panel::top("shortcut-titlebar")
                .exact_size(METRICS.chrome.toolbar_height)
                .frame(theme::settings_title_frame(ui.style()))
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        #[cfg(target_os = "macos")]
                        theme::reserve_window_controls(ui);
                        crate::window_logo::show(ui, &captures);
                        ui.label(RichText::new("Keyboard shortcuts").strong());
                        #[cfg(not(target_os = "macos"))]
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, UiIcon::Close, "Close Keyboard shortcuts").clicked()
                            {
                                close_requested = true;
                            }
                        });
                    });
                });
            egui::CentralPanel::default()
                .frame(theme::settings_content_frame(ui.style()))
                .show(ui, |ui| {
                    editor_action = shortcut_editor::show(
                        ui,
                        &mut self.shortcut_editor,
                        shortcut_editor::ShortcutEditorInput {
                            settings: &self.settings,
                            pending_settings: self.pending_settings.as_ref(),
                        },
                    );
                });
        });
        if let Some(action) = editor_action {
            self.apply_shortcut_editor_action(action, context);
        }
        if close_requested {
            self.shortcut_editor_visible = false;
            self.shortcut_editor.capture = None;
            let target = if self.settings_visible {
                scoped_child_viewport_id(context, "tiptoptyp-settings")
            } else {
                context.viewport_id()
            };
            crate::window_host::focus(context, target, crate::window_host::FocusCause::UserAction);
        }
    }

    fn apply_shortcut_editor_action(
        &mut self,
        action: shortcut_editor::ShortcutEditorAction,
        context: &egui::Context,
    ) {
        match action {
            shortcut_editor::ShortcutEditorAction::BeginCapture(action) => {
                self.shortcut_editor.capture = Some(action);
                self.shortcut_editor.notice = None;
            }
            shortcut_editor::ShortcutEditorAction::CancelCapture => {
                self.shortcut_editor.capture = None;
                self.shortcut_editor.notice = None;
            }
            shortcut_editor::ShortcutEditorAction::Disable(action) => {
                let mut edited = self.settings_snapshot();
                edited.shortcut_overrides.set(action, None);
                self.shortcut_editor.capture = None;
                self.shortcut_editor.notice = Some(format!("Disabled {}", action.label()));
                self.queue_settings(edited, context);
            }
            shortcut_editor::ShortcutEditorAction::Reset(action) => {
                let mut edited = self.settings_snapshot();
                edited.shortcut_overrides.reset(action);
                self.shortcut_editor.notice = Some(format!("Restored {}", action.label()));
                self.queue_settings(edited, context);
            }
            shortcut_editor::ShortcutEditorAction::ResetAll => {
                let mut edited = self.settings_snapshot();
                edited.shortcut_overrides.reset_all();
                self.shortcut_editor.notice = Some("Restored all default shortcuts".to_owned());
                self.queue_settings(edited, context);
            }
        }
    }

    pub(super) fn show_typst_overrides_window(&mut self, context: &egui::Context) {
        if !self.typst_overrides_visible
            || self.document_workflow.modal().is_some()
            || self.rename_dialog.is_some()
            || self.pending_tool_picker.is_some()
        {
            return;
        }

        let deterministic = self.snapshot_scene == Some(UiSnapshotScene::TypstOverridesWindow);
        let rendered_dark = self.typst_overrides_dark;
        let mut selected_dark = rendered_dark;
        let mut edited = if deterministic {
            AppSettings::default()
        } else {
            self.pending_settings
                .clone()
                .unwrap_or_else(|| self.settings.clone())
        };
        if deterministic {
            let overrides = edited.typst_overrides.for_dark_mut(rendered_dark);
            overrides
                .get_mut_or_default(TypstSyntaxRole::Function)
                .weight = Some(theme::FONT_WEIGHT_BOLD);
        }

        let request = theme_request_for_appearance(&edited, rendered_dark);
        let (preview_theme, fallback) = self
            .imported_theme
            .as_ref()
            .filter(|theme| theme.dark_mode == rendered_dark)
            .map_or_else(
                || load_active_theme_or_fallback(&request),
                |theme| (theme.clone(), None),
            );
        if deterministic {
            let accent = preview_theme.palette.accent;
            let overrides = edited.typst_overrides.for_dark_mut(rendered_dark);
            overrides
                .get_mut_or_default(TypstSyntaxRole::Keyword)
                .foreground = Some(accent);
            overrides
                .get_mut_or_default(TypstSyntaxRole::Raw)
                .background = Some(Rgba {
                a: METRICS.syntax.override_sample_background_alpha,
                ..accent
            });
        }
        let appearance = if preview_theme.dark_mode {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };
        let style = theme::style_for_semantic_palette(
            context.style_of(appearance).as_ref(),
            preview_theme.dark_mode,
            preview_theme.palette,
        );
        let syntax_palette = theme::syntax_palette_from_semantic(preview_theme.palette);
        let original_overrides = edited.typst_overrides.clone();
        let captures = self.captures.clone();
        let mut close_requested = false;

        let viewport = child_viewport_builder(
            egui::ViewportBuilder::default()
                .with_title("tiptoptyp Typst Overrides")
                .with_inner_size([
                    METRICS.chrome.typst_overrides_width,
                    METRICS.chrome.typst_overrides_height,
                ])
                .with_min_inner_size(METRICS.chrome.typst_overrides_min_size)
                .with_fullsize_content_view(true)
                .with_title_shown(false)
                .with_titlebar_shown(false)
                .with_maximize_button(false)
                .with_maximized(false)
                .with_fullscreen(false),
        );
        crate::viewport_fonts::show_immediate(
            context,
            scoped_child_viewport_id(context, "tiptoptyp-typst-overrides"),
            viewport,
            |ui, class| {
                captures.begin_viewport(ui.ctx(), "typst-overrides");
                ui.set_style(style.clone());
                theme::apply_compact_tool_spacing(ui);
                if class != egui::ViewportClass::EmbeddedWindow {
                    ui.ctx().set_theme(appearance);
                    crate::child_view::sync_native_theme(ui.ctx(), appearance);
                }
                let overrides_tooltip_id = typst_overrides_hover_tooltip_id(ui.ctx());
                ui.ctx()
                    .data_mut(|data| data.remove::<HoverTooltipOverlay>(overrides_tooltip_id));
                close_requested |= ui.ctx().input(|input| input.viewport().close_requested());
                if ui.ctx().input(|input| input.viewport().fullscreen) == Some(true) {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                }
                ui.painter()
                    .rect_filled(ui.max_rect(), 0.0, ui.visuals().panel_fill);

                let title_rect = Rect::from_min_size(
                    ui.max_rect().min,
                    egui::vec2(ui.max_rect().width(), METRICS.chrome.toolbar_height),
                );
                let drag = ui.interact(
                    title_rect,
                    ui.id().with("typst-overrides-window-drag"),
                    Sense::drag(),
                );
                if drag.drag_started() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                egui::Panel::top("typst-overrides-titlebar")
                    .exact_size(METRICS.chrome.toolbar_height)
                    .frame(theme::settings_title_frame(ui.style()))
                    .show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            #[cfg(target_os = "macos")]
                            theme::reserve_window_controls(ui);
                            crate::window_logo::show(ui, &captures);
                            ui.label(RichText::new("Typst overrides").strong());
                            #[cfg(not(target_os = "macos"))]
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button(ui, UiIcon::Close, "Close Typst overrides").clicked()
                                {
                                    close_requested = true;
                                }
                            });
                        });
                    });
                egui::CentralPanel::default()
                    .frame(theme::settings_content_frame(ui.style()))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            theme::apply_compact_control_spacing(ui);
                            ui.label(RichText::new("Appearance").strong());
                            ui.selectable_value(&mut selected_dark, false, "Light");
                            ui.selectable_value(&mut selected_dark, true, "Dark");
                            ui.separator();
                            if crate::app::icons::action_button_enabled(
                                ui,
                                !edited.typst_overrides.for_dark(rendered_dark).is_empty(),
                                "Reset this appearance",
                            )
                            .clicked()
                            {
                                edited.typst_overrides.for_dark_mut(rendered_dark).clear();
                            }
                        });
                        if let Some(reason) = &fallback {
                            fallback_notice(ui, "Theme fallback", reason);
                        }
                        ui.separator();
                        let scroll_area = egui::ScrollArea::both()
                            .id_salt("typst-overrides-scroll")
                            .auto_shrink([false, false]);
                        let scroll_area = if deterministic {
                            // Snapshot scenes must not inherit the persisted scroll memory of
                            // an earlier interactive window. Otherwise a fresh capture can begin
                            // halfway through the table and hide the headers being verified.
                            scroll_area.scroll_offset(Vec2::ZERO)
                        } else {
                            scroll_area
                        };
                        scroll_area.show(ui, |ui| {
                            show_typst_override_editor(
                                ui,
                                edited.typst_overrides.for_dark_mut(rendered_dark),
                                syntax_palette,
                                &preview_theme.syntect_theme,
                                &self.font_configuration.editor_weight_support,
                            );
                        });
                    });
                if let Some(tooltip) = ui
                    .ctx()
                    .data(|data| data.get_temp::<HoverTooltipOverlay>(overrides_tooltip_id))
                {
                    show_local_tooltip_card(
                        ui.ctx(),
                        tooltip.anchor,
                        &tooltip.detail,
                        tooltip.opacity,
                    );
                }
                captures.end_glow_viewport(ui, "typst-overrides");
            },
        );

        self.typst_overrides_dark = selected_dark;
        if close_requested {
            self.typst_overrides_visible = false;
        }
        if !deterministic && edited.typst_overrides != original_overrides {
            self.queue_settings(edited, context);
        }
    }

    fn apply_settings_actions(
        &mut self,
        actions: Vec<super::settings_panel::SettingsAction>,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        use super::settings_panel::SettingsAction;
        for action in actions {
            match action {
                SettingsAction::OpenDocumentation(url) => self.open_external_link(&url),
                SettingsAction::ChooseTool(target) => {
                    self.choose_tool_binary(target, frame, context)
                }
                SettingsAction::ShowOverrides { dark } => {
                    self.typst_overrides_dark = dark;
                    self.typst_overrides_visible = true;
                }
                SettingsAction::ShowSnippets => {
                    self.snippets_visible = true;
                    context.request_repaint();
                    crate::window_host::focus(
                        context,
                        scoped_child_viewport_id(context, super::snippet_window::SALT),
                        crate::window_host::FocusCause::UserAction,
                    );
                }
                SettingsAction::EditSnippet(selection) => {
                    self.snippet_window.lock().unwrap().request_entry(selection);
                    self.snippets_visible = true;
                    context.request_repaint();
                    context.request_repaint_of(scoped_child_viewport_id(
                        context,
                        super::snippet_window::SALT,
                    ));
                    crate::window_host::focus(
                        context,
                        scoped_child_viewport_id(context, super::snippet_window::SALT),
                        crate::window_host::FocusCause::UserAction,
                    );
                }
                SettingsAction::ShowShortcuts => self.shortcut_editor_visible = true,
                SettingsAction::RefreshTools => self.tool_refresh_requested = true,
                SettingsAction::ShowPackages => {
                    self.settings_visible = false;
                    self.open_package_manager(context);
                }
                SettingsAction::RetryTinymist => self.restart_tinymist(),
                SettingsAction::RestartLtex => self.ltex.restart(),
                SettingsAction::RedownloadLtex
                | SettingsAction::DownloadLiquid
                | SettingsAction::DownloadDiagnosticFix => {
                    let component = if matches!(action, SettingsAction::RedownloadLtex) {
                        crate::resource_repair::Component::Ltex
                    } else if matches!(action, SettingsAction::DownloadLiquid) {
                        crate::resource_repair::Component::Liquid
                    } else {
                        crate::resource_repair::Component::DiagnosticFix
                    };
                    if let Err(error) =
                        crate::resource_repair::start(component, &self.settings_snapshot(), context)
                    {
                        self.notice = Some(Notice {
                            message: error,
                            kind: NoticeKind::Error,
                        });
                    }
                }
                SettingsAction::CancelResourceRepair => crate::resource_repair::cancel(),
                SettingsAction::ClearBiberCache => self.clear_biber_cache(context),
                SettingsAction::Update(edited) => self.queue_settings(*edited, context),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        capabilities::{CapabilityCache, CapabilityInputs, build_requirement},
        tex::settings::{BuildDriver, BuildEngine, TexSettings},
        toolchain::{ToolKind, ToolOrigin},
    };
    use egui_kittest::{Harness, kittest::Queryable as _};

    #[test]
    fn pdf_service_chip_tracks_cached_system_engine_and_driver_without_tectonic() {
        let missing = |kind: ToolKind| ToolResolution {
            bundled_program: None,
            command: Default::default(),
            kind,
            program: PathBuf::from("/not-discovered-by-this-test").join(kind.binary_name()),
            origin: ToolOrigin::Missing,
            fallback_reason: Some(format!("{} is missing", kind.label())),
        };
        let mut cache = CapabilityCache::discover();
        let mut harness = Harness::builder()
            .with_size(Vec2::new(300.0, 100.0))
            .build_ui_state(
                |ui, state: &mut ServiceState| {
                    super::super::settings_controls::show_service_status_chip(ui, "PDF", state);
                },
                ServiceState::Ready("Preview ready".into()),
            );
        for (engine_available, driver_available, driver, enabled, expected) in [
            (true, true, BuildDriver::Latexmk, true, "Ready"),
            (true, false, BuildDriver::Latexmk, true, "Failed"),
            (true, false, BuildDriver::Direct, true, "Ready"),
            (false, true, BuildDriver::Direct, true, "Failed"),
            (false, false, BuildDriver::Latexmk, false, "Disabled"),
        ] {
            let tex = TexSettings {
                build_engine: BuildEngine::XeLatex,
                build_driver: driver,
                build_enabled: enabled,
                ..Default::default()
            };
            let ready = || ServiceState::Ready("Preview ready".into());
            let snapshot = cache.snapshot(CapabilityInputs {
                document: DocumentKind::Tex,
                preview_document: DocumentKind::Tex,
                build_requirement: build_requirement(
                    DocumentKind::Tex,
                    &missing(ToolKind::Typst),
                    &tex,
                    &missing(ToolKind::Tectonic),
                    engine_available,
                    driver_available,
                ),
                editor_tool: missing(ToolKind::Texlab),
                interactive_tool: missing(ToolKind::Tinymist),
                lsp: ready(),
                interactive_preview: ready(),
                pdf_generation: ready(),
                pdf_rendering: ready(),
                interactive_preview_supported: true,
            });
            *harness.state_mut() = snapshot.pdf_generation;
            harness.run();
            harness.get_by_label("PDF");
            harness.get_by_label(expected);
        }
    }
}
