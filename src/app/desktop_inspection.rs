//! Read-only observations for externally driven desktop journeys.
use super::*;
impl EditorApp {
    pub(super) fn publish_desktop_inspection(
        &self,
        context: &egui::Context,
        status_lane: &status_overlay::Lane,
        status_bar_top: f32,
        floating_status: (usize, Option<Rect>),
    ) {
        crate::desktop_test::observe_wheel_input(context);
        let viewport = format!("{:?}", context.viewport_id());
        if !crate::desktop_test::requested_for(&viewport) {
            return;
        }
        if let Some(webview) = &self.webview
            && let Some(epoch) = crate::desktop_test::request_renderer(&viewport)
            && webview
                .evaluate_script_with_callback(
                    include_str!("desktop_preview_probe.js"),
                    move |value| crate::desktop_test::renderer_observed(epoch, value),
                )
                .is_err()
        {
            crate::desktop_test::renderer_observed(epoch, "null".into());
        }
        let panel_id = crate::child_view::viewport_scoped_id(
            context,
            if self.bottom_panel.is_maximized() {
                "bottom-panel-maximized"
            } else {
                "bottom-panel"
            },
        );
        let panel = egui::PanelState::load(context, panel_id).map(|state| {
            let rect = state.outer_rect;
            [rect.left(), rect.top(), rect.right(), rect.bottom()]
        });
        let cursor = egui::text_edit::TextEditState::load(context, source_editor_id(context))
            .and_then(|state| state.cursor.char_range())
            .map(|range| [range.primary.index.0, range.secondary.index.0]);
        // The system print panel exposes its buttons through Accessibility,
        // but its parent window's AXSheets list can be empty.
        let native_sheet = |viewport| {
            crate::native_window::for_viewport(context, viewport)
                .is_some_and(|window| window.has_attached_sheet())
        };
        let folding = &self.tabs.current_record().folding;
        let controls = self.preview_controls_snapshot();
        let preview = self.preview_status_snapshot();
        let palette = self.preview_palette(context, self.preview.dark);
        let (
            settings_query_fingerprint,
            settings_text_input_focused,
            settings_json,
            settings_category,
        ) = {
            let settings_window = self.settings_window.lock().unwrap();
            (
                crate::desktop_test::fingerprint(&settings_window.ui.query),
                settings_window.text_input_focused,
                serde_json::json!({"fingerprint": settings_window.ui.json_draft.as_ref().map(|draft| crate::desktop_test::fingerprint(&draft.text)), "visible": settings_window.ui.shows_json(), "query": settings_window.ui.json_query, "valid": settings_window.ui.json_draft.as_ref().is_some_and(|draft| draft.validation.is_ok()), "saved": settings_window.ui.json_draft.as_ref().is_some_and(|draft| draft.saved)}),
                settings_window.ui.category.title(),
            )
        };
        let snippets = self.settings.snippets.iter().map(|s| serde_json::json!({"prefix": s.prefix, "language": s.language, "scope": s.scope, "line_start": s.line_start, "enabled": s.enabled, "placeholder_open": s.placeholder_open, "placeholder_close": s.placeholder_close, "description": crate::desktop_test::fingerprint(&s.description), "body": crate::desktop_test::fingerprint(&s.body)})).collect::<Vec<_>>();
        let resource_repair = crate::resource_repair::status();
        let mut observation = serde_json::json!({
            "viewport": format!("{:?}", context.viewport_id()),
            "native_size": eframe::window_host::window(context, context.viewport_id()).map(|w| { let s = w.inner_size().to_logical::<f64>(w.scale_factor()); [s.width, s.height] }),
            "frame": context.cumulative_frame_nr(),
            "focused": context.input(|input| input.viewport().focused),
            "minimized": context.input(|input| input.viewport().minimized),
            "tabs": self.tabs.len(),
            "tab_order": self.tabs.ids().collect::<Vec<_>>(),
            "active_tab_id": self.tabs.active_id(),
            "preview_tab_id": self.tabs.preview_id(),
            "path": self.document().path(),
            "source_bytes": self.document().source().len(),
            "revision": format!("{:?}", self.document().revision()),
            "preview_path": self.preview_document_path(),
            "preview_backend": preview.backend_label(),
            "preview_requested_backend": format!("{:?}", preview.requested_backend),
            "preview_pdfium_ready": self.pdfium_preview.ready_for(self.preview.content.pdf()),
            "preview_native_ready": preview.native_ready,
            "preview_failure": preview.failure_reason(),
            "dark": context.theme() == egui::Theme::Dark,
            "comfy": self.settings.comfy_background && self.settings.comfy_text,
            "page_dark": self.preview.dark,
            "dark_images": self.settings.dark_images,
            "asset_preview_dark": self.asset_preview.dark,
            "asset_image_ready": self.document().kind() == DocumentKind::Image && matches!(self.asset_preview.status, PreviewStatus::Ready(_)) && self.asset_preview.has_resident_pages(),
            "asset_image_pixels": self.asset_preview.content.pages().first().and_then(|page| page.resident.as_ref()).filter(|resident| resident.is_usable()).map(|resident| resident.rgba.iter().take(16).copied().collect::<Vec<_>>()),
            "expected_palette": [palette.0.to_array(), palette.1.to_array()],
            "webview_palette": self.webview_style.map(|style| [style.palette.0.to_array(), style.palette.1.to_array()]),
            "pdfium_palette": self.pdfium_preview.inspected_palette(),
            "panel": self.bottom_panel.selected().map(|tab| format!("{tab:?}")),
            "panel_rect": panel,
            "panel_maximized": self.bottom_panel.is_maximized(),
            "find_visible": self.find_bar.visible,
            "find_focused": self.find_bar.child_focused,
            "replace_visible": self.find_bar.replace_visible,
            "settings_visible": self.settings_visible,
            "table_editor_open": self.table_editor.is_some(),
            "settings_help_visible": self.settings_window.lock().unwrap().ui.shows_help(),
            "settings_json": settings_json,
            "writing_language": self.settings.writing_language,
            "settings_query_fingerprint": settings_query_fingerprint,
            "settings_text_input_focused": settings_text_input_focused,
        });
        observation["native_document_sheet"] = native_sheet(context.viewport_id()).into();
        observation["active_color_theme"] = self
            .imported_theme
            .as_ref()
            .and_then(|theme| theme.name.as_deref())
            .into();
        observation["window_theme_visible"] = self.window_theme_scope.is_some().into();
        observation["native_preview_sheet"] =
            native_sheet(scoped_child_viewport_id(context, "preview-window")).into();
        observation["undo_history_current"] = serde_json::json!(
            self.document()
                .history_entries()
                .find(|entry| entry.current)
                .map(|entry| entry.index)
        );
        observation["history_diff"] = self
            .history_diff
            .as_ref()
            .map_or(serde_json::Value::Null, history_diff::Review::inspect);
        observation["comfy_background"] = self.settings.comfy_background.into();
        observation["comfy_text"] = self.settings.comfy_text.into();
        observation["tex_number_hint_placement"] =
            format!("{:?}", self.settings.tex_number_hint_placement).into();
        let hints = if self.view_mode != ViewMode::Preview {
            tex_inline_hints::inspection(context)
        } else {
            Vec::new()
        };
        observation["tex_number_hints"] = hints
            .iter()
            .filter(|hint| hint["number"].is_string())
            .cloned()
            .collect::<Vec<_>>()
            .into();
        observation["tex_inline_hints"] = hints
            .into_iter()
            .filter(|hint| hint["detail"].is_object())
            .collect::<Vec<_>>()
            .into();
        observation["references_query"] = crate::desktop_test::fingerprint(
            self.explorer
                .query(crate::explorer::ExplorerSection::References),
        )
        .into();
        observation["read_only_rejection"] = serde_json::json!({
            "visible": editor_read_only::visible(context, source_editor_id(context), self.document().key())
        });
        observation["file_dialog"] =
            self.rename_dialog
                .as_ref()
                .map_or(serde_json::Value::Null, |dialog| {
                    serde_json::json!({
                        "create": dialog.create,
                        "name_fingerprint": crate::desktop_test::fingerprint(&dialog.name),
                        "path": dialog.path,
                        "error": dialog.error,
                    })
                });
        observation["auto_pair_delimiters"] = serde_json::json!(self.settings.auto_pair_delimiters);
        observation["rainbow_brackets"] = self.settings.rainbow_brackets.enabled.into();
        observation["highlight_syntax"] = self.generic_highlighter.inspected_syntax().into();
        observation["matching_delimiters"] = cursor
            .filter(|range| range[0] == range[1])
            .and_then(|range| {
                self.editor_data
                    .inspected_matching_delimiters(self.document().key(), range[0])
            })
            .map(|pair| pair.each_ref().map(|range| [range.start, range.end]))
            .into();
        observation["auto_save"] = serde_json::json!(self.settings.auto_save);
        observation["markdown_preamble_fingerprint"] =
            crate::desktop_test::fingerprint(&self.settings.markdown_preamble).into();
        observation["indent_spaces"] = serde_json::json!(self.settings.indent_spaces);
        observation["harper_enabled"] = serde_json::json!(self.settings.english_grammar);
        observation["diagnostic_detail"] = crate::tool_profiles::selected_all(&self.settings)
            .map(crate::tool_profiles::ToolProfile::label)
            .into();
        observation["tool_profiles"] = serde_json::Value::Object(
            crate::tool_reference::ReferenceId::ALL
                .into_iter()
                .map(|id| {
                    (
                        id.key().to_owned(),
                        crate::tool_profiles::selected(id, &self.settings)
                            .map(crate::tool_profiles::ToolProfile::label)
                            .into(),
                    )
                })
                .collect(),
        );
        observation["tool_reference"] = super::tool_reference::opened(
            context,
            scoped_child_viewport_id(context, "tiptoptyp-settings"),
        )
        .map(|id| id.key())
        .into();
        observation["synctex_available"] = self
            .preview
            .content
            .pdf()
            .is_some_and(|bytes| {
                self.pdfium_source_jump_available(false, &self.preview_document_path(), bytes)
            })
            .into();
        observation["palette_visible"] = self.command_palette_visible().into();
        observation["vim_mode"] = self.vim_mode_name().into();
        observation["status_history"] = match &self.app_popup {
            Some(AppPopup::StatusLog { history, .. }) => history.lock().unwrap().inspection(),
            _ => serde_json::json!({"visible": false}),
        };
        observation["tex_quick_fix_visible"] = self.tex_quick_fix_panel().is_some().into();
        observation["tex_quick_fix_checking"] = matches!(
            &self.app_popup,
            Some(AppPopup::TexQuickFix { model, .. }) if model.checking()
        )
        .into();
        observation["tex_quick_fix_rules"] = match &self.app_popup {
            Some(AppPopup::TexQuickFix { model, .. }) => serde_json::json!(model.visible_rules()),
            _ => serde_json::Value::Null,
        };
        observation["latexdiff"] = self.latexdiff_inspection();
        observation["tex_documentation"] = self.tex_documentation_inspection();
        observation["citation"] = self.citation_inspection();
        observation["git_setup"] = self.git_setup_inspection(context);
        observation["git"] = self.git.desktop_inspection();
        observation["overleaf"] = self.overleaf_inspection();
        observation["palette_query_fingerprint"] =
            crate::desktop_test::fingerprint(&self.command_palette.query).into();
        observation["tex_formatter"] = serde_json::to_value(self.settings.tex.formatter).unwrap();
        observation["document_kind"] = format!("{:?}", self.document().kind()).into();
        observation["demo_file"] = self.demo.inspection();
        observation["workspace_creation"] = self.workspace_creation_inspection();
        observation["workspace_chooser_visible"] = self.workspace_chooser_visible.into();
        observation["workspace_root_fingerprint"] =
            crate::desktop_test::fingerprint(&self.workspace_root.to_string_lossy()).into();
        observation["template_picker_open"] = self.template_picker.is_some().into();
        let index = &self.project_index;
        let path_id = |path: &Path| crate::desktop_test::fingerprint(&path.to_string_lossy());
        let reference_rows = |rows: &[crate::project_index::ReferenceEntry]| {
            rows.iter().take(64).map(|row| serde_json::json!({
            "name":crate::desktop_test::fingerprint(&row.label), "path":path_id(&row.path), "line":row.line
        })).collect::<Vec<_>>()
        };
        let compiled_labels = self.preview.compiled_tex_labels();
        let label_rows = index
            .tags
            .iter()
            .take(64)
            .map(|row| {
                let number = compiled_labels
                    .and_then(|labels| {
                        labels.displayed(&row.label, row.tex_kind, index.tex_mathtools)
                    })
                    .map(|label| crate::desktop_test::fingerprint(&label.number));
                serde_json::json!({
                    "name":crate::desktop_test::fingerprint(&row.label), "path":path_id(&row.path),
                    "line":row.line, "number":number
                })
            })
            .collect::<Vec<_>>();
        observation["project_index"] = serde_json::json!({
            "pending":self.project_index_job.is_running() || self.project_index_deadline.is_pending(),
            "outline":index.outline.iter().take(64).map(|row| serde_json::json!({"name":crate::desktop_test::fingerprint(&row.title),"path":path_id(&row.path),"line":row.line,"level":row.level})).collect::<Vec<_>>(),
            "symbols":index.symbols.iter().take(64).map(|row| serde_json::json!({"name":crate::desktop_test::fingerprint(&row.name),"path":path_id(&row.path),"line":row.line})).collect::<Vec<_>>(),
            "packages":index.packages.iter().take(64).map(|name|crate::desktop_test::fingerprint(name)).collect::<Vec<_>>(),
            "labels":label_rows,"references":reference_rows(&index.references),
            "subfiles":index.subfiles.iter().take(64).map(|path|path_id(path)).collect::<Vec<_>>(),
            "warning":index.warning().map(crate::desktop_test::fingerprint)
        });
        observation["palette_selected"] = self
            .command_palette
            .selected_action()
            .map(command_palette::Command::id)
            .into();
        observation["palette_results"] = self
            .command_palette
            .result_actions()
            .map(command_palette::Command::id)
            .collect::<Vec<_>>()
            .into();
        observation["palette_enabled"] = self
            .command_palette
            .enabled_actions()
            .map(command_palette::Command::id)
            .collect::<Vec<_>>()
            .into();
        observation["interface_theme"] =
            serde_json::to_value(self.settings.interface_theme).unwrap();
        observation["editor_effects"] = serde_json::to_value(self.settings.editor_effects).unwrap();
        observation["typing_particles"] =
            editor_particles::inspected(context, source_editor_id(context), self.document().key());
        observation["reveal_animation_options"] = serde_json::json!({
            "source": self.settings.source_reveal_animation,
            "preview": self.settings.preview_reveal_animation,
        });
        observation["settings_category"] = settings_category.into();
        observation["compact_layout_controls"] = self.settings.compact_layout_controls.into();
        observation["preview_follow_edits"] = serde_json::json!(self.settings.preview_follow_edits);
        observation["tex_preview_follow_edits"] =
            serde_json::json!(self.settings.tex_preview_follow_edits);
        observation["pdfium_render"] = self.pdfium_preview.inspected_render();
        observation["fullscreen"] = context
            .input(|input| input.viewport().fullscreen.unwrap_or(false))
            .into();
        observation["window_background"] =
            serde_json::to_value(self.settings.window_background).unwrap();
        observation["native_background"] =
            crate::window_background::inspection(context, context.viewport_id());
        observation["settings_native_background"] = crate::window_background::inspection(
            context,
            scoped_child_viewport_id(context, "tiptoptyp-settings"),
        );
        observation["mitex_enabled"] = self.document().config().is_some().into();
        observation["ascii_punctuation"] = self.settings.ascii_punctuation.into();
        observation["native_ime_area"] = crate::native_window::for_viewport(
            context,
            context.viewport_id(),
        )
        .and_then(|view| view.ime_cursor_area())
        .and_then(|(local, first_responder)| {
            let origin = context.input(|input| input.viewport().inner_rect)?.min;
            Some(serde_json::json!({
                "rect": crate::native_window::ime_screen_rect(origin, local, context.zoom_factor()),
                "local_rect": local,
                "first_responder": first_responder,
                "source": "NSTextInputClient.firstRectForCharacterRange",
            }))
        })
        .into();
        {
            let snippets = self.snippet_window.lock().unwrap();
            observation["snippet_editor_visible"] = self.snippets_visible.into();
            observation["snippet_editor_query_fingerprint"] =
                crate::desktop_test::fingerprint(snippets.search_query()).into();
            observation["snippet_editor_fields"] = snippets.field_fingerprints();
            observation["snippet_editor_focused"] = snippets.focused.into();
            observation["snippet_editor_text_focused"] = snippets.text_input_focused.into();
        }
        observation["snippets"] = snippets.into();
        observation["snippet_presets"] = self.settings.snippet_presets.iter().map(|s| serde_json::json!({"prefix": s.prefix, "language": s.language, "scope": s.scope, "line_start": s.line_start, "enabled": s.enabled, "placeholder_open": s.placeholder_open, "placeholder_close": s.placeholder_close, "description": crate::desktop_test::fingerprint(&s.description), "body": crate::desktop_test::fingerprint(&s.body)})).collect::<Vec<_>>().into();
        let find_viewport = scoped_child_viewport_id(context, find_bar::VIEWPORT_SALT);
        let controls_owner = if self.preview_controls_in_popout() {
            scoped_child_viewport_id(context, "preview-window")
        } else {
            context.viewport_id()
        };
        let controls_viewport =
            crate::child_view::child_viewport_id(controls_owner, preview_controls::SALT);
        let hover_tooltip_id = native_hover_tooltip_id(context);
        let mut interaction = serde_json::json!({
            "source_fingerprint": crate::desktop_test::fingerprint(self.document().source()),
            "cursor": cursor,
            "pointer": context.input(|input| input.pointer.hover_pos()).map(|position| [position.x, position.y]),
            "dirty": self.document().is_dirty(),
            "modal_open": self.document_workflow.modal().is_some(),
            "view_mode": format!("{:?}", self.view_mode),
            "explorer_visible": self.explorer.panel_visible(),
            "explorer_maximized": self.explorer.maximized_section(true).map(|section| section.title()),
            "line_wrap": self.settings.line_wrap,
            "line_numbers": self.settings.line_numbers,
            "sticky_context": self.settings.sticky_context_rows,
            "fold_headers": folding.regions.iter().map(|region| region.line).collect::<Vec<_>>(),
            "fold_collapsed": folding.regions.iter().filter(|region| folding.is_collapsed(region.line)).map(|region| region.line).collect::<Vec<_>>(),
            "find_query_fingerprint": crate::desktop_test::fingerprint(&self.find_bar.query),
            "find_case": self.find_bar.case_sensitive,
            "find_regex": self.find_bar.regex,
            "find_native_height": context.input(|input| input.raw.viewports.get(&find_viewport).and_then(|viewport| viewport.inner_rect)).map(|rect| rect.height()),
            "find_measured_height": self.find_bar.native_height,
            "find_selected": self.find_bar.search.selected_ordinal(),
            "preview_surface_exists": self.webview.is_some(),
            "preview_surface_visible": self.webview_applied.is_some_and(|state| state.visible()),
            "settings_highlight": settings_highlight(context, scoped_child_viewport_id(context, "tiptoptyp-settings")).map(|target| target.label()),
            "preview_controls_visible": eframe::window_host::window(context, controls_viewport).and_then(|window| window.is_visible()),
            "preview_controls_measured_size": self.preview_controls.inspected_size().map(|size| [size.x, size.y]),
            "preview_controls_size": context.input(|input| input.raw.viewports.get(&controls_viewport).and_then(|viewport| viewport.inner_rect)).map(|rect| [rect.width(), rect.height()]),
            "preview_controls_position": context.input(|input| input.raw.viewports.get(&controls_viewport).and_then(|viewport| viewport.outer_rect)).map(|rect| [rect.min.x, rect.min.y]),
            "hover_tooltip_open": context.data(|data| data.get_temp::<HoverTooltipOverlay>(hover_tooltip_id).is_some()),
            "preview_controls_open": self.preview_controls.open,
            "preview_popout": self.preview_controls.popout.is_some(),
            "preview_outline": self.preview_controls.outline,
            "preview_page": controls.page,
            "preview_search_offset": self.web_search_offset,
            "preview_search_query_fingerprint": crate::desktop_test::fingerprint(&self.web_search_query),
            "preview_pages": controls.count,
            "preview_zoom": controls.zoom,
            "preview_back": controls.back,
            "preview_forward": controls.forward,
            "diagnostic_count": self.diagnostic_regions.visible_count(),
            "completion_visible": self.editor_completion.as_ref().is_some_and(|completion| !completion.items.is_empty()),
            "completion_count": self.editor_completion.as_ref().map_or(0, |completion| completion.items.len()),
            "completion_selected": self.editor_completion.as_ref().map(|completion| completion.selected),
        });
        interaction["raw_diagnostic_count"] =
            (self.preview.diagnostics.len() + self.preview.editor_diagnostics.len()).into();
        interaction["diagnostic_rows"] = self
            .preview
            .diagnostics
            .iter()
            .chain(&self.preview.editor_diagnostics)
            .enumerate()
            .map(|(index, diagnostic)| {
                serde_json::json!({
                    "index": index,
                    "provider": diagnostic.provider,
                    "message_fingerprint": crate::desktop_test::fingerprint(&diagnostic.message),
                    "line": diagnostic.location.map(|location| location.line),
                    "column": diagnostic.location.map(|location| location.column),
                    "suppressed": self.diagnostic_regions.is_suppressed(index),
                })
            })
            .collect::<Vec<_>>()
            .into();
        interaction["workspace_content"] = serde_json::json!(format!(
            "{:?}",
            workspace_view::content_view(
                self.tabs.is_empty(),
                self.document().kind(),
                self.source_preview_available(),
                self.view_mode,
                self.preview_source_popped_out()
            )
        ));
        interaction["asset_pdfium_ready"] = serde_json::json!(
            self.pdfium_asset
                .ready_for(self.asset_preview.content.pdf())
        );

        let font_name = self.editor_completion.as_ref().and_then(|completion| {
            let item = completion.items.get(completion.selected)?;
            (item.origin == crate::lsp::protocol::CompletionOrigin::Font)
                .then_some((completion.selected, item.label.as_str()))
        });
        interaction["completion_font_name"] = font_name.map(|(_, name)| name).into();
        interaction["completion_font_name_ready"] = font_name
            .is_some_and(|(index, name)| crate::font_preview::name_is_ready(context, index, name))
            .into();
        interaction["editor_lsp_ready"] = self.editor_lsp_ready().into();
        interaction["completion_current"] = self
            .editor_completion
            .as_ref()
            .is_some_and(|completion| {
                let (generation, uri) = self.editor_lsp_identity();
                completion.key == self.document().key()
                    && completion.version == revision_as_i32(self.document().revision())
                    && completion.provenance.is_current(generation, uri)
            })
            .into();
        interaction["completion_notice"] = self
            .notice
            .as_ref()
            .map(|notice| notice.message.as_str())
            .into();
        interaction["status_message"] = self.status_message(Instant::now()).0.as_ref().into();
        interaction["floating_status_history"] = self.settings.floating_status_history.into();
        interaction["floating_status_count"] = floating_status.0.into();
        let rect_coordinates = |rect: Rect| [rect.left(), rect.top(), rect.right(), rect.bottom()];
        interaction["status_message_lane"] = serde_json::json!(rect_coordinates(status_lane.rect));
        interaction["status_bar_top"] = status_bar_top.into();
        interaction["floating_status_first_row"] =
            serde_json::json!(floating_status.1.map(rect_coordinates));
        interaction["completion_labels"] = self
            .editor_completion
            .as_ref()
            .map(|completion| {
                completion
                    .items
                    .iter()
                    .map(|item| item.label.as_str())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
            .into();
        interaction["completion_origins"] = serde_json::json!(
            self.editor_completion
                .as_ref()
                .map(|completion| completion
                    .items
                    .iter()
                    .map(|item| item.origin.label())
                    .collect::<Vec<_>>())
                .unwrap_or_default()
        );
        interaction.as_object_mut().unwrap().extend(
            serde_json::json!({
            "background_activity": self.background_activity.label(),
            "source_snapshot_frozen": self.parked_source.is_frozen(),
            "explorer_snapshot_frozen": self.parked_explorer.is_frozen(),
            "terminal_snapshot_frozen": self.parked_terminal.is_frozen(),
            "texlab_ready": self.tex_service.ready(crate::tex::Provider::Texlab),
            "tex_settings_fingerprint": crate::desktop_test::fingerprint(&serde_json::to_string(&self.settings.tex).unwrap_or_default()),
            "tex_build_engine": self.settings.tex.build_engine.label(),
            "tex_magic": self.current_tex_build().map(|info| serde_json::json!({"entry":info.entry,"engine":info.engine.label()})),
            "badness_ready": self.tex_service.ready(crate::tex::Provider::Badness),
            "tex_diagnostic_counts": self.tex_diagnostics.iter().map(|diagnostics| diagnostics.len()).collect::<Vec<_>>(),
            "badness_visible_codes": self.preview.editor_diagnostics.iter().enumerate().filter(|(index, diagnostic)| !self.diagnostic_regions.is_suppressed(self.preview.diagnostics.len() + index) && diagnostic.provider.as_deref() == Some("Badness")).filter_map(|(_,d)|diagnostic_code(d)).collect::<Vec<_>>(),
            "tex_diagnostics_current": self.activity.diagnostics[1..].iter().map(|key| *key == Some(self.document().key())).collect::<Vec<_>>(),
            "completion_pending": self.activity.completion.is_some(),
            "resource_repair": {"busy": resource_repair.busy, "status": resource_repair.message},
            "ltex": {
                "enabled": self.settings.ltex.enabled, "mode": format!("{:?}", self.settings.ltex.mode),
                "current": self.ltex.current(self.document().key()),
                "state": self.ltex.activity().label(),
                "count": self.ltex.diagnostics.len(),
                "locations": self.ltex.diagnostics.iter().filter_map(|d| d.location.map(|l| [l.line,l.column])).collect::<Vec<_>>(),
                "rules": self.ltex.diagnostics.iter().filter_map(|d| d.correction.as_ref().and_then(|c| c.rule.as_ref())).collect::<Vec<_>>(),
                "suggestions": self.ltex.diagnostics.iter().filter_map(|d| d.correction.as_ref()).map(|c| c.replacements.len()).sum::<usize>(),
                "paths": self.ltex.diagnostics.iter().map(|d| match &d.source { DiagnosticSource::File(p) => Some(p.display().to_string()), _ => None }).collect::<Vec<_>>(),
            },
            "writing_count": self.writing.diagnostics.len(),
            "writing_lines": self.writing.diagnostics.iter().filter_map(|diagnostic| diagnostic.line()).collect::<Vec<_>>(),
            "writing_fingerprint": crate::desktop_test::fingerprint(&format!("{:?}", self.writing.diagnostics)),
            "writing_pending": matches!(self.writing.activity(), crate::activity::Activity::Pending(_) | crate::activity::Activity::Running),
            "pdf_output_state": format!("{:?}", self.pdf_output_status()),
            "pdf_output_pending": self.document_workflow.pending_export.is_some(),
            "pdf_output_revision": self.pdf_output_key().revision,
            "compile_indicator_spinning": self.compile_indicator_spinning(),
            "preview_generation": format!("{:?}", self.tinymist_sync.generation()),
            }).as_object().unwrap().clone(),
        );
        interaction["version_history"] = self
            .version_history
            .as_ref()
            .map(|dialog| dialog.inspect(&self.pdfium_preview))
            .unwrap_or_else(|| {
                serde_json::json!({
                    "visible": false, "loading": false, "count": 0, "left": null, "right": null,
                    "selected": [null, null], "can_restore": [false, false], "rendering": false, "preview": null, "error": null,
                })
            });
        interaction["liquid"] = self.liquid_inspection();
        interaction["diagnostic_fix"] = self.diagnostic_fix_inspection();
        interaction["tex_refactor"] = self.tex_refactor_inspection();
        let marker_pair = |markers: &crate::comment_controls::Markers| {
            serde_json::json!({
                "off_fingerprint": crate::desktop_test::fingerprint(&markers.off),
                "on_fingerprint": crate::desktop_test::fingerprint(&markers.on),
            })
        };
        interaction["comment_controls"] = serde_json::json!({
            "both": marker_pair(&self.settings.comment_controls.both),
            "formatting": marker_pair(&self.settings.comment_controls.formatting),
            "diagnostics": marker_pair(&self.settings.comment_controls.diagnostics),
        });
        interaction["harper_dictionary_fingerprint"] = serde_json::json!(
            crate::desktop_test::fingerprint(&self.settings.harper_dictionary)
        );
        interaction["harper_rule_overrides"] =
            serde_json::json!(&self.settings.harper_rule_overrides);
        interaction["writing_rules"] = serde_json::json!(
            self.writing
                .diagnostics
                .iter()
                .filter_map(|diagnostic| diagnostic
                    .correction
                    .as_ref()
                    .and_then(|correction| correction.rule.as_ref()))
                .collect::<Vec<_>>()
        );
        interaction["harper_ignore_capitalized_names"] =
            serde_json::json!(self.settings.harper_ignore_capitalized_names);
        interaction["writing_current"] = serde_json::json!(
            !self.tabs.is_empty()
                && self.writing.current(
                    self.document().key(),
                    self.settings.english_grammar && !self.tex_spellcheck_disabled(),
                    self.settings.unicode_warnings,
                    self.settings.writing_language
                )
        );
        interaction["writing_locations"] = serde_json::json!(
            self.writing
                .diagnostics
                .iter()
                .filter_map(|diagnostic| diagnostic
                    .location
                    .map(|location| [location.line, location.column]))
                .collect::<Vec<_>>()
        );
        interaction["writing_paths"] = serde_json::json!(
            self.writing
                .diagnostics
                .iter()
                .filter_map(|diagnostic| match &diagnostic.source {
                    DiagnosticSource::File(path) => Some(path),
                    _ => None,
                })
                .collect::<Vec<_>>()
        );
        interaction["formatting_phase"] = serde_json::json!(self.formatting.phase());
        interaction["auto_pair_phase"] = serde_json::json!(self.auto_pair_input.phase());
        interaction["hover_phase"] =
            serde_json::json!(self.editor_hover.as_ref().map(|hover| match &hover.phase {
                HoverPhase::Unrequested => "unrequested",
                HoverPhase::Pending => "pending",
                HoverPhase::Complete(_) => "complete",
                HoverPhase::Unavailable => "unavailable",
            }));
        interaction["preview_follow_phase"] = serde_json::json!(self.preview_follow.phase_name());
        interaction["process_close_owner"] =
            serde_json::json!(self.process_close.map(|key| serde_json::json!({
                "owner": format!("{:?}", key.owner), "epoch": key.epoch, "revision": key.revision,
            })));
        interaction["save_operation"] =
            self.document_workflow
                .current_save()
                .map_or(serde_json::Value::Null, |operation| {
                    serde_json::json!({
                        "id": operation.id.value(),
                        "domain": match operation.domain {
                            crate::workflow::SaveDomain::Local => "local",
                            crate::workflow::SaveDomain::Overleaf => "overleaf",
                            crate::workflow::SaveDomain::Offline => "offline",
                        },
                        "document_owner": format!("{:?}", operation.key.owner),
                        "document_epoch": operation.key.epoch,
                        "document_revision": operation.key.revision,
                    })
                });
        interaction["autofix"] = self.autofix.inspect();
        interaction["autofix_rules"] = serde_json::to_value(&self.settings.autofix).unwrap();
        interaction["autofix_on_manual_save"] =
            serde_json::json!(self.settings.autofix_on_manual_save);
        interaction["autofix_on_autosave"] = serde_json::json!(self.settings.autofix_on_autosave);
        interaction["format_after_math_conversion"] =
            serde_json::json!(self.settings.format_after_math_conversion);
        interaction["explorer_panel_width"] = serde_json::json!(
            egui::PanelState::load(context, explorer_panel_id(context)).map(|state| state.size().x)
        );
        interaction["table_draft"] = self.table_editor.as_ref().map_or(
            serde_json::Value::Null,
            table_workbench::TableEditorDialog::desktop_inspection,
        );
        interaction["table_samples"] = self.table_samples.inspect();
        interaction["compilation_paused"] = serde_json::json!(self.compilation_paused);
        interaction["compiler_diagnostic_count"] = serde_json::json!(
            (0..self.preview.diagnostics.len())
                .filter(|&index| !self.diagnostic_regions.is_suppressed(index))
                .count()
        );
        interaction["terminal_off"] = serde_json::json!(self.terminal.is_off());
        interaction["terminal_status"] = serde_json::json!(self.terminal.status_text());
        interaction["terminal_count"] = serde_json::json!(self.terminal.len());
        interaction["terminal_active"] = serde_json::json!(self.terminal.active_index());
        interaction["terminal_find"] = self.terminal.inspect_find(context);
        interaction["terminal_content_revision"] =
            serde_json::json!(self.terminal.content_revision_for_test());
        interaction["independent_main_dividers"] =
            serde_json::json!(self.settings.independent_main_dividers);
        interaction["indentation_guides"] = serde_json::json!(self.settings.indentation_guides);
        interaction["highlight_local_uses"] = serde_json::json!(self.settings.highlight_local_uses);
        interaction["highlight_rules"] = serde_json::json!(self.settings.highlight_rules.len());
        let hover_viewport = scoped_child_viewport_id(context, "diagnostic-tooltip-overlay");
        interaction["native_hover_window"] =
            serde_json::json!(eframe::window_host::window(context, hover_viewport).is_some());
        let hover_geometry_id = tooltip_geometry_id(context);
        let hover_geometry =
            context.data(|data| data.get_temp::<TooltipGeometry>(hover_geometry_id));
        let rect_json =
            |rect: Rect| serde_json::json!([rect.min.x, rect.min.y, rect.width(), rect.height()]);
        interaction["hover_tooltip_rect"] = hover_geometry
            .map(|geometry| rect_json(geometry.card))
            .into();
        interaction["hover_tooltip_origin"] = hover_geometry
            .map(|geometry| rect_json(geometry.origin))
            .into();
        let hover_tooltip =
            context.data(|data| data.get_temp::<HoverTooltipOverlay>(hover_tooltip_id));
        interaction["hover_tooltip_kind"] = hover_tooltip
            .as_ref()
            .map(|tooltip| format!("{:?}", tooltip.kind))
            .into();
        interaction["hover_tooltip_fingerprint"] = hover_tooltip
            .as_ref()
            .map(|tooltip| crate::desktop_test::fingerprint(&tooltip.detail))
            .into();

        interaction["source_reveal"] = reveal::editor_observation(context)
            .map(|state| serde_json::json!({
                "active": state.active, "center": state.center, "target": state.target,
                "viewport": state.viewport, "elapsed_ms": state.elapsed_ms, "char_index": state.char_index,
            }))
            .unwrap_or(serde_json::Value::Null);
        interaction["preview_reveal"] = self.pdfium_preview.inspected_reveal();
        interaction["git_overview"] =
            crate::git::editor::overview::inspection(context).unwrap_or(serde_json::Value::Null);
        interaction["git_hunk_count"] = serde_json::json!(self.git_editor.hunks.len());
        interaction["git_hunk_popup_line"] = serde_json::json!(if let Some(diff) =
            &self.document_diff
        {
            let at = self.last_editor_caret.map_or(0, |c| c.char_index);
            let line = self
                .document()
                .source()
                .chars()
                .take(at)
                .filter(|&c| c == '\n')
                .count();
            diff.hunks
                .iter()
                .flat_map(|h| &h.changes)
                .find(|c| c.lines.contains(&line) || (c.lines.is_empty() && c.lines.start == line))
                .map(|c| c.lines.start)
        } else {
            None
        });
        interaction["git_diff_open"] = serde_json::json!(self.document_diff.is_some());
        interaction["git_diff_lines"] = serde_json::json!(
            self.document_diff
                .as_ref()
                .map(|diff| [diff.before.lines().count(), diff.current.lines().count()])
        );
        interaction["git_diff_builds"] =
            serde_json::json!(self.document_diff.as_ref().map(|diff| diff.builds));
        interaction["git_diff_changed_pairs"] =
            serde_json::json!(self.document_diff.as_ref().map(|diff| {
                diff.pairs
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.changed)
                    .map(|(i, _)| i)
                    .collect::<Vec<_>>()
            }));
        interaction["git_diff_hunks"] =
            serde_json::json!(self.document_diff.as_ref().map(|diff| {
                diff.hunks
                    .iter()
                    .filter_map(|h| h.changes.first().map(|c| c.lines.start))
                    .collect::<Vec<_>>()
            }));
        interaction["editor_panel_width"] = serde_json::json!(
            egui::PanelState::load(context, editor_panel_id(context)).map(|p| p.size().x)
        );
        interaction["editor_panel_rect"] = serde_json::json!(
            egui::PanelState::load(context, editor_panel_id(context)).map(|panel| {
                let rect = panel.outer_rect;
                [rect.left(), rect.top(), rect.right(), rect.bottom()]
            })
        );
        interaction["explorer_focused"] = serde_json::json!(
            self.explorer
                .focused_section()
                .map(|section| section.title())
        );
        #[cfg(target_os = "macos")]
        {
            interaction["preview_zoom_overlay"] = self.webview_snapshot.inspect();
        }
        interaction["preview_keyboard_focused"] =
            serde_json::json!(if self.pdfium_preview_requested() {
                self.pdfium_preview.has_focus(context)
            } else {
                self.preview_controls.web.focused
                    && self.webview_applied.is_some_and(|state| state.visible())
            });
        interaction["preview_controls_target"] =
            serde_json::json!(match self.preview_controls.target {
                preview_controls::Target::Source => "source",
                preview_controls::Target::Asset(_) => "asset",
            });
        interaction["preview_query_fingerprint"] = serde_json::json!(
            crate::desktop_test::fingerprint(&self.preview_controls.query)
        );
        interaction["preview_controls_local_position"] = serde_json::json!(
            self.preview_controls
                .position
                .map(|point| [point.x, point.y])
        );
        interaction["interface_scale"] = serde_json::json!(context.zoom_factor());
        let editor_id = source_editor_id(context);
        interaction["bottom_panel_keyboard_focused"] = serde_json::json!(
            self.bottom_panel.is_visible()
                && context.input(|input| input.focused)
                && egui::PanelState::load(context, panel_id)
                    .is_some_and(|state| { theme::focus_is_inside(context, state.outer_rect) })
        );
        interaction["activity_view"] = self.activity.view.inspect();
        interaction["activity_keyboard_focused"] =
            serde_json::json!(self.activity_focused(context, context.viewport_id()));
        interaction["problems"] = self.problems.inspect();
        interaction["problems_keyboard_focused"] =
            serde_json::json!(self.problems_focused(context, context.viewport_id()));
        interaction["editor_keyboard_focused"] =
            serde_json::json!(context.memory(|m| m.has_focus(editor_id)));
        interaction["terminal_keyboard_focused"] =
            serde_json::json!(self.terminal_focused(context, context.viewport_id()));
        interaction["drawing"] = self.symbol_drawing.inspection(
            self.document().kind() == DocumentKind::Tex || self.document().config().is_some(),
            self.settings.handwriting,
        );
        observation
            .as_object_mut()
            .unwrap()
            .extend(interaction.as_object().unwrap().clone());
        crate::desktop_test::publish(observation);
    }
}
