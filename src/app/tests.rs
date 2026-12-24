use super::completion_popup::completion_popup_position;
use super::settings_controls::*;
use super::*;
use crate::{
    builtin_themes, presentation::active_theme_request, settings::ToolPreference,
    syntax_theme::TypstStyleOverrides, toolchain::ToolOrigin,
};

#[test]
fn retained_diagnostic_tooltip_tracks_edits_and_resolved_diagnostics() {
    for change in ["resolved", "edited", "different", "unchanged"] {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        app.document_mut().replace_unprojected_untitled("#broken");
        app.preview.diagnostics = vec![Diagnostic {
            correction: None,
            provider: None,
            severity: DiagnosticSeverity::Error,
            source: DiagnosticSource::Main,
            location: Some(crate::diagnostics::DiagnosticLocation { line: 1, column: 1 }),
            message: "Unknown variable".into(),
            details: Vec::new(),
        }];
        app.mark_diagnostics_changed();
        let origin = Rect::from_min_size(Pos2::ZERO, Vec2::splat(20.0));
        app.diagnostic_tooltip = Some(DiagnosticTooltipOverlay {
            source: app.diagnostic_presentation(),
            line: 1,
            origin,
            anchor: origin.left_bottom(),
            severity: DiagnosticSeverity::Error,
            detail: "Unknown variable".into(),
        });
        let interaction = tooltip_interaction_id(&context);
        context.data_mut(|data| data.insert_temp(interaction, TooltipInteractionState::new(1)));
        match change {
            "resolved" => app.preview.diagnostics.clear(),
            "edited" => {
                app.document_mut()
                    .edit(CCursorRange::default(), |source| source.clear());
            }
            "different" => app.preview.diagnostics[0].message = "Different problem".into(),
            _ => {}
        }
        app.mark_diagnostics_changed();
        app.refresh_diagnostic_tooltip(&context);
        assert_eq!(
            app.diagnostic_tooltip.is_some(),
            change == "unchanged",
            "{change}"
        );
        assert_eq!(
            context.data(|data| data
                .get_temp::<TooltipInteractionState>(interaction)
                .is_some()),
            change == "unchanged"
        );
    }
}

#[test]
fn editor_resize_preserves_visible_caret_or_offscreen_caret_viewport_center() {
    for (offscreen, line_wrap) in [(false, true), (true, true), (false, false), (true, false)] {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        app.settings.line_wrap = line_wrap;
        app.settings.sticky_context_rows = false;
        let line =
            "A wrapped line with αβ and enough text to reflow when its panel becomes narrower.\n";
        app.document_mut()
            .replace_unprojected_untitled(line.repeat(150));
        let cursor = CCursor::new(line.chars().count() * 60 + 15);
        app.pending_editor_selection = Some(if offscreen {
            EditorSelection::PreserveFocus(cursor.index.0..cursor.index.0)
        } else {
            EditorSelection::Focus(cursor.index.0..cursor.index.0)
        });
        let mut time = 0.0;
        let mut frame = |app: &mut EditorApp, size| {
            time += 1.0;
            context
                .run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        time: Some(time),
                        ..Default::default()
                    },
                    |ui| app.show_editor(ui),
                )
                .drop_without_applying_deltas();
        };
        let snapshot_id = source_editor_id(&context).with("resize-anchor");
        let snapshot = || {
            context.data(|data| {
                data.get_temp::<editor_scroll::Snapshot>(snapshot_id)
                    .unwrap()
            })
        };
        for _ in 0..4 {
            frame(&mut app, Vec2::new(800.0, 500.0));
        }
        let before = snapshot();
        let anchor = if offscreen {
            app.store_editor_cursor(&context, CCursorRange::one(CCursor::new(0)));
            let center = before
                .galley
                .cursor_from_pos(before.viewport.center() - before.galley_pos);
            before.galley.cursor_begin_of_paragraph(&center)
        } else {
            cursor
        };
        let screen_y = |s: &editor_scroll::Snapshot| {
            s.galley.pos_from_cursor(anchor).center().y + s.galley_pos.y
        };
        let original_y = screen_y(&before);
        assert!(original_y > before.viewport.top() && original_y < before.viewport.bottom());
        for width in [500.0, 400.0, 650.0, 800.0] {
            for _ in 0..3 {
                frame(&mut app, Vec2::new(width, 500.0));
            }
            let current = snapshot();
            assert!(
                (screen_y(&current) - original_y).abs() < 1.0,
                "offscreen={offscreen}, width={width}: {original_y} -> {}",
                screen_y(&current)
            );
        }
        let stable = snapshot();
        assert!(
            stable
                .resize_anchor(app.document().key(), stable.available_size, cursor)
                .is_none()
        );
        assert!(
            stable
                .resize_anchor(
                    app.document().key().after_edit(),
                    Vec2::new(300.0, 500.0),
                    cursor
                )
                .is_none()
        );
    }
}

#[test]
fn background_parking_respects_owned_focus_and_retains_the_preview_document() {
    use crate::window_host::InputFocus;
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    app.lifecycle = DocumentLifecycle::Active;
    app.snapshot_scene = None;
    let owner = egui::ViewportId::from_hash_of("background document");
    let sibling = egui::ViewportId::from_hash_of("other document");
    let preview = crate::child_view::child_viewport_id(owner, "preview-window");
    let controls = crate::child_view::child_viewport_id(preview, preview_controls::SALT);
    let key = app.document().key();
    assert!(
        app.preview
            .content
            .offer_disk_preview(crate::pdf::test_pdf().into())
    );

    let now = Instant::now();
    let grace = Duration::from_secs(60);
    assert_eq!(
        app.observe_background_activity(&context, owner, InputFocus::Focused(sibling), now),
        Some(grace)
    );
    assert_eq!(
        app.observe_background_activity(
            &context,
            owner,
            InputFocus::Focused(controls),
            now + grace
        ),
        None
    );
    assert!(!app.background_activity.is_parked());
    assert_eq!(
        app.observe_background_activity(&context, owner, InputFocus::Unfocused, now + grace),
        Some(grace)
    );
    assert_eq!(
        app.observe_background_activity(&context, owner, InputFocus::Unfocused, now + grace * 2),
        None
    );
    assert!(app.background_activity.is_parked());
    assert_eq!(app.document().key(), key);
    assert!(app.preview.content.is_disk_preview());
    assert_eq!(
        app.observe_background_activity(
            &context,
            owner,
            InputFocus::Focused(preview),
            now + grace * 2
        ),
        None
    );
    assert!(!app.background_activity.is_parked());
    assert!(app.preview.content.is_disk_preview());
}

#[test]
fn empty_workspace_retires_only_its_own_source_viewport_payloads() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let root = egui::ViewportId::ROOT;
    let sibling = egui::ViewportId::from_hash_of("source-cache-sibling");
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    let mut other = EditorApp::dormant_window_for_tests(&context, directory.path().into(), sibling);
    let raw_input = |viewport_id| {
        let mut input = egui::RawInput {
            viewport_id,
            ..Default::default()
        };
        input.viewports.insert(viewport_id, Default::default());
        input
    };
    let show = |app: &mut EditorApp, owner| {
        app.document_mut()
            .replace_unprojected_untitled("= Title\nA paragraph.");
        let mut id = None;
        context
            .run_ui(raw_input(owner), |ui| {
                app.show_editor(ui);
                id = Some(source_editor_id(ui.ctx()));
            })
            .drop_without_applying_deltas();
        id.unwrap()
    };
    let root_editor = show(&mut app, root);
    let sibling_editor = show(&mut other, sibling);
    let has_layout = |editor: egui::Id| {
        context.data(|data| {
            data.get_temp::<editor_scroll::Snapshot>(editor.with("resize-anchor"))
                .is_some()
        })
    };
    assert!(has_layout(root_editor));
    assert!(has_layout(sibling_editor));
    assert!(!app.highlighter.parsed().text().is_empty());
    let mut native = egui::text_edit::TextEditState::load(&context, root_editor)
        .unwrap()
        .undoer();
    let first = (CCursorRange::default(), "first".to_owned());
    let latest = (CCursorRange::default(), "latest".to_owned());
    native.add_undo(&first);
    native.add_undo(&latest);
    assert!(!native.has_undo(&latest));
    context
        .run_ui(raw_input(root), |ui| app.empty_workspace(ui.ctx()))
        .drop_without_applying_deltas();
    assert!(!has_layout(root_editor));
    assert!(has_layout(sibling_editor));
    assert!(egui::text_edit::TextEditState::load(&context, root_editor).is_none());
    assert!(egui::text_edit::TextEditState::load(&context, sibling_editor).is_some());
    assert!(app.highlighter.parsed().text().is_empty());
}

#[test]
fn typing_before_a_tex_label_keeps_the_split_width() {
    use crate::tex::labels::{AuxRecord, CompiledLabels, aux_record};

    for line_wrap in [true, false] {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let path = root.join("main.tex");
        let source = "\\label{sec:example}. See \\ref{sec:example}.\n";
        std::fs::write(&path, source).unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.clone());
        app.settings.line_wrap = line_wrap;
        app.settings.sticky_context_rows = false;
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            path.clone(),
            DocumentKind::Tex,
            None,
        );
        app.tabs.adopt_active_preview();
        app.project_index = crate::project_index::analyze_project(&root, &path, &BTreeMap::new());
        let Some(AuxRecord::Label(key, label)) = aux_record(r"\newlabel{sec:example}{{12}{1}}")
        else {
            panic!("fixture must define a compiled label number");
        };
        let mut labels = CompiledLabels::default();
        labels.record(key, label);
        app.preview.accept_compiler_artifact(
            ArtifactKey::unversioned(app.document().revision()),
            Arc::from(b"fixture PDF".as_slice()),
            Some(Arc::new(labels)),
        );
        // This width ends between device pixels at 125% scaling.
        let width = 359.0;
        let panel = egui::Id::new("label-width-editor");
        let frame = |app: &mut EditorApp, events| {
            let mut bounds = None;
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 300.0))),
                events,
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(1.25);
            context
                .run_ui(input, |ui| {
                    let editor = egui::Panel::left(panel)
                        .frame(theme::content_panel_frame(ui.style()))
                        .resizable(true)
                        .default_size(width)
                        .min_size(120.0)
                        .max_size(620.0)
                        .show(ui, |ui| {
                            app.show_editor(ui);
                        })
                        .response
                        .rect;
                    let preview = egui::CentralPanel::default()
                        .show(ui, |ui| {
                            ui.label("Preview");
                        })
                        .response
                        .rect;
                    bounds = Some((editor, preview));
                })
                .drop_without_applying_deltas();
            bounds.unwrap()
        };
        app.pending_editor_selection = Some(EditorSelection::Focus(0..0));
        frame(&mut app, vec![]);
        let before = frame(&mut app, vec![]);
        assert_eq!(before.0.width(), width);
        let hints = context.data(|data| {
            data.get_temp::<Arc<tex_inline_hints::InlineHints>>(
                source_editor_id(&context).with("tex-inline-hints"),
            )
        });
        assert!(hints.is_some(), "fixture must render label hints");
        for keystrokes in 1..=64 {
            let after = frame(&mut app, vec![egui::Event::Text("x".into())]);
            assert_eq!(
                after, before,
                "the split resized after {keystrokes} keystrokes with wrapping {line_wrap}"
            );
            assert_eq!(
                egui::PanelState::load(&context, panel).unwrap().outer_rect,
                before.0
            );
        }
        assert_eq!(
            app.document().source(),
            &format!("{}{source}", "x".repeat(64))
        );
        assert_eq!(frame(&mut app, vec![]), before);
    }
}

#[test]
fn find_overlay_stays_above_sticky_rows_after_sticky_layer_promotion() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    app.snapshot_scene = Some(UiSnapshotScene::FindStickyContext);
    app.prepare_qa_scene(&context);
    let frame = |app: &mut EditorApp| {
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 500.0))),
                    ..Default::default()
                },
                |ui| app.show_editor(ui),
            )
            .drop_without_applying_deltas()
    };
    for _ in 0..3 {
        frame(&mut app);
    }
    let sticky = egui::LayerId::new(
        egui::Order::Middle,
        viewport_scoped_id(&context, "sticky-context-overlay"),
    );
    let find = find_bar::overlay_layer(&context);
    let overlap = context.memory(|memory| {
        memory
            .area_rect(sticky.id)
            .unwrap()
            .intersect(memory.area_rect(find.id).unwrap())
    });
    assert!(overlap.is_positive(), "fixture must overlap the overlays");
    context.move_to_top(sticky);
    frame(&mut app);
    assert_eq!(context.layer_id_at(overlap.center()), Some(find));
}

#[test]
fn pdfium_routes_canonical_artifacts_without_duplicate_rendering_or_webview_work() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    app.settings.preview_preference = PreviewPreference::Pdfium;
    app.preview.set_requested_backend(PreviewPreference::Pdfium);
    assert!(app.pdfium_preview_requested());
    assert!(app.preview_processing_enabled());
    assert!(!app.interactive_preview_requested());
    assert_eq!(app.preview_status_snapshot().backend_label(), "PDFium");
    for interactive_source in [true, false] {
        for native_supported in [true, false] {
            let status = app
                .preview
                .status_snapshot(interactive_source, true, native_supported, 0);
            assert_eq!(
                status.effective_backend,
                crate::preview::PreviewBackend::Pdfium
            );
            assert!(status.failure_reason().is_none());
        }
    }
}

#[test]
fn file_navigation_to_untitled_backing_reuses_the_editor() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
    app.document_mut()
        .replace_unprojected_untitled("first\nsecond");
    let path = app.tinymist_document_path();
    app.navigate_file_location(path, None, Some((2, 1)), "index entry");
    assert!(
        app.document_workflow.take_action().is_none(),
        "private backing is not another document"
    );
    assert_eq!(
        app.pending_editor_selection,
        Some(EditorSelection::Focus(6..6))
    );
}

#[test]
fn explorer_view_returns_navigation_without_effects_and_does_not_paint_hidden_git() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let root = Path::new("/workspace");
    let path = root.join("main.typ");
    let index = ProjectIndex {
        outline: vec![crate::project_index::OutlineEntry {
            path: path.clone(),
            line: 7,
            level: 1,
            title: "Destination".into(),
        }],
        ..Default::default()
    };
    let statuses = crate::git::editor::FileStatuses::default();
    let mut harness = Harness::builder()
        .with_size(Vec2::new(320.0, 700.0))
        .build_ui_state(
            |ui, state: &mut (ExplorerPanelState, Option<(PathBuf, usize)>)| {
                let output = explorer_view::show(
                    ui,
                    explorer_view::Input {
                        status: None,
                        root,
                        label: "/workspace",
                        read_only: false,
                        snapshot: None,
                        index: &index,
                        tex_labels: None,
                        history: None,
                        project_kind: DocumentKind::Typst,
                        active: Some(&path),
                        preview: Some(&path),
                        statuses: &statuses,
                        error: None,
                        order: ExplorerOrder::default(),
                        git_visible: false,
                        tex: false,
                        handwriting: Default::default(),
                    },
                    &mut state.0,
                    &mut crate::handwriting::Drawing::default(),
                    |_| panic!("hidden Git must not be painted"),
                );
                if output.index_target.is_some() {
                    state.1 = output.index_target;
                }
                assert!(!output.refresh && !output.change_root && !output.repaint);
                assert!(output.open.is_none() && output.git.is_none());
            },
            (ExplorerPanelState::default(), None),
        );
    harness.run();
    assert!(harness.state().1.is_none());
    harness.get_by_label("Destination").click();
    harness.run();
    assert_eq!(harness.state().1, Some((path.clone(), 7)));
    assert_eq!(index.outline[0].path, path, "painting borrows its index");
}

#[test]
fn live_editor_redo_restores_the_cursor_after_inserted_or_replaced_text() {
    for (original, typed) in [("", "zzz"), ("old", "é🙂z")] {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        app.snapshot_scene = None;
        let prefix = "α🙂 before\n";
        let start = prefix.chars().count();
        let before = format!("{prefix}{original}\nafter");
        app.document_mut().replace_unprojected_untitled(&before);
        let frame = |app: &mut EditorApp, events| {
            context
                .run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 500.0))),
                        events,
                        ..Default::default()
                    },
                    |ui| app.show_editor(ui),
                )
                .drop_without_applying_deltas();
        };
        frame(&mut app, Vec::new());
        app.store_editor_cursor(
            &context,
            CCursorRange::two(
                CCursor::new(start),
                CCursor::new(start + original.chars().count()),
            ),
        );
        let editor_id = source_editor_id(&context);
        context.memory_mut(|memory| memory.request_focus(editor_id));
        frame(&mut app, vec![egui::Event::Text(typed.into())]);
        let after = format!("{prefix}{typed}\nafter");
        let after_cursor = start + typed.chars().count();
        assert_eq!(app.document().source(), &after);
        assert_eq!(
            app.editor_snapshot(&context).cursor.primary.index.0,
            after_cursor
        );

        app.undo_editor(&context, false);
        frame(&mut app, Vec::new());
        assert_eq!(app.document().source(), &before);
        let selection = app.editor_snapshot(&context).cursor.as_sorted_char_range();
        assert_eq!(
            selection.start.0..selection.end.0,
            start..start + original.chars().count()
        );

        // Cursor-only navigation after Undo must not redirect Redo's caret.
        app.store_editor_cursor(&context, CCursorRange::one(CCursor::new(0)));
        frame(&mut app, Vec::new());
        app.undo_editor(&context, true);
        frame(&mut app, Vec::new());
        assert_eq!(app.document().source(), &after);
        let cursor = app.editor_snapshot(&context).cursor;
        assert_eq!(cursor.primary.index.0, after_cursor);
        assert_eq!(cursor.secondary.index.0, after_cursor);
        frame(&mut app, vec![egui::Event::Text("!".into())]);
        assert_eq!(app.document().source(), &format!("{prefix}{typed}!\nafter"));
    }
}

#[test]
fn live_editor_redo_restores_the_caret_after_grouped_typing() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    app.snapshot_scene = None;
    app.document_mut()
        .replace_unprojected_untitled("before\n\nafter");
    let frame = |app: &mut EditorApp, time, events| {
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 500.0))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| app.show_editor(ui),
            )
            .drop_without_applying_deltas();
    };
    frame(&mut app, 0.0, Vec::new());
    app.store_editor_cursor(&context, CCursorRange::one(CCursor::new(7)));
    let editor_id = source_editor_id(&context);
    context.memory_mut(|memory| memory.request_focus(editor_id));
    for index in 1..=3 {
        frame(
            &mut app,
            f64::from(index) * 0.5,
            vec![egui::Event::Text("z".into())],
        );
    }
    let mut time = 2.0;
    for _ in 0..2 {
        for (redo, count) in [(false, 0), (true, 3)] {
            app.undo_editor(&context, redo);
            frame(&mut app, time, Vec::new());
            time += 0.5;
            assert_eq!(
                app.document().source(),
                &format!("before\n{}\nafter", "z".repeat(count))
            );
            let cursor = app.editor_snapshot(&context).cursor;
            assert_eq!(cursor.primary.index.0, 7 + count);
            assert_eq!(cursor.secondary.index.0, 7 + count);
        }
    }
}

#[test]
fn source_navigation_takes_editor_focus_even_with_find_open() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.document_mut()
        .replace_unprojected_untitled("alpha beta gamma");
    app.find_bar.visible = true;
    app.find_bar.request_focus();
    context
        .run_ui(Default::default(), |ui| {
            app.show_editor(ui);
        })
        .drop_without_applying_deltas();
    app.apply_editor_location(None, Some((1, 1)));
    context
        .run_ui(Default::default(), |ui| {
            app.show_editor(ui);
        })
        .drop_without_applying_deltas();
    let editor_id = source_editor_id(&context);
    assert!(context.memory(|memory| memory.has_focus(editor_id)));
    assert!(
        app.find_bar.visible,
        "navigation should not close the Find bar"
    );
}

#[test]
fn document_transition_reset_clears_shared_editor_transients() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.document_mut()
        .replace_unprojected_untitled("alpha beta");
    let key = app.document().key();
    let source = app.document().source().clone();
    app.find_bar.search.next(&source, key, "alpha", true, false);
    app.pending_editor_selection = Some(EditorSelection::Focus(0..0));
    app.editor_attention = Some(EditorAttention::arm(0));
    assert!(app.find_bar.search.selected().is_some());

    app.reset_transient_editor_state();

    assert!(app.pending_editor_selection.is_none());
    assert!(app.editor_attention.is_none());
    assert!(app.find_bar.search.selected().is_none());
}

#[test]
fn mac_word_navigation_after_source_jump_reaches_text_edit() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    context.set_os(egui::os::OperatingSystem::Mac);
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.snapshot_scene = None;
    app.document_mut()
        .replace_unprojected_untitled("alpha beta gamma");
    app.pending_editor_selection = Some(EditorSelection::Focus(0..0));
    for _ in 0..2 {
        context
            .run_ui(Default::default(), |ui| app.show_editor(ui))
            .drop_without_applying_deltas();
    }
    context
        .run_ui(
            egui::RawInput {
                events: vec![
                    egui::Event::ModifiersChanged(Modifiers::ALT),
                    egui::Event::Key {
                        key: egui::Key::ArrowRight,
                        physical_key: Some(egui::Key::ArrowRight),
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::ALT,
                    },
                ],
                ..Default::default()
            },
            |ui| {
                app.handle_shortcuts(ui.ctx(), None);
                app.show_editor(ui);
            },
        )
        .drop_without_applying_deltas();
    let state = egui::text_edit::TextEditState::load(&context, source_editor_id(&context)).unwrap();
    assert_eq!(state.cursor.char_range().unwrap().primary.index.0, 5);
}

#[test]
fn navigation_entry_points_focus_only_their_owner_and_keep_mac_arrow_shortcuts() {
    for owner in [
        egui::ViewportId::ROOT,
        egui::ViewportId::from_hash_of("navigation-secondary"),
    ] {
        for route in ["index", "problems", "preview"] {
            let directory = tempfile::tempdir().unwrap();
            let context = egui::Context::default();
            context.set_os(egui::os::OperatingSystem::Mac);
            let mut app =
                EditorApp::dormant_window_for_tests(&context, directory.path().into(), owner);
            app.document_mut()
                .replace_unprojected_untitled("alpha beta gamma");
            let path = directory.path().join("main.typ");
            app.document_mut()
                .rename(path.clone(), DocumentKind::Typst)
                .unwrap();
            app.find_bar.visible = true;
            app.find_bar.request_focus();
            let raw = || {
                let mut input = egui::RawInput {
                    viewport_id: owner,
                    ..Default::default()
                };
                input.viewports.insert(owner, Default::default());
                input
            };
            context
                .run_ui(raw(), |ui| {
                    app.show_editor(ui);
                })
                .drop_without_applying_deltas();
            match route {
                "index" => app.navigate_file_location(path, None, Some((1, 1)), "index test"),
                "problems" => app.jump_to_diagnostic(Diagnostic {
                    correction: None,
                    provider: None,
                    severity: DiagnosticSeverity::Error,
                    source: DiagnosticSource::Main,
                    location: Some(DiagnosticLocation { line: 1, column: 1 }),
                    message: "test".into(),
                    details: Vec::new(),
                }),
                "preview" => app.follow_tinymist_location(
                    url::Url::from_file_path(path).unwrap().as_str(),
                    Some(&LspRange {
                        start: LspPosition::new(0, 0),
                        end: LspPosition::new(0, 0),
                    }),
                ),
                _ => unreachable!(),
            }
            let output = context.run_ui(raw(), |ui| {
                app.show_editor(ui);
            });
            let focused: Vec<_> = output
                .viewport_output
                .iter()
                .filter_map(|(id, output)| {
                    output
                        .commands
                        .iter()
                        .any(|command| matches!(command, egui::ViewportCommand::Focus))
                        .then_some(*id)
                })
                .collect();
            assert_eq!(focused, vec![owner], "{route}");
            output.drop_without_applying_deltas();
            assert!(app.pending_editor_selection.is_none());
            for (modifiers, key, expected) in [
                (Modifiers::ALT, egui::Key::ArrowRight, 5),
                (Modifiers::ALT, egui::Key::ArrowLeft, 0),
                (Modifiers::MAC_CMD, egui::Key::ArrowRight, 16),
                (Modifiers::MAC_CMD, egui::Key::ArrowLeft, 0),
            ] {
                let mut input = raw();
                input.events = vec![
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: true,
                        repeat: false,
                        modifiers,
                    },
                ];
                let output = context.run_ui(input, |ui| {
                    app.handle_shortcuts(ui.ctx(), None);
                    app.show_editor(ui);
                    let state =
                        egui::text_edit::TextEditState::load(ui.ctx(), source_editor_id(ui.ctx()))
                            .unwrap();
                    assert_eq!(
                        state.cursor.char_range().unwrap().primary.index.0,
                        expected,
                        "{route}: {key:?}"
                    );
                });
                assert!(
                    !output.viewport_output.values().any(|output| output
                        .commands
                        .iter()
                        .any(|command| matches!(command, egui::ViewportCommand::Focus))),
                    "focus transfer is one-shot"
                );
                output.drop_without_applying_deltas();
            }
        }
    }
}

#[test]
fn find_selection_preserves_find_focus_and_does_not_activate_native_window() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    app.document_mut()
        .replace_unprojected_untitled("alpha beta alpha");
    app.find_bar.visible = true;
    app.find_bar.request_focus();
    app.find_bar.query = "alpha".into();
    context
        .run_ui(Default::default(), |ui| {
            app.show_editor(ui);
        })
        .drop_without_applying_deltas();
    let focused = context.memory(|memory| memory.focused());
    app.apply_find_actions(&context, false, true, false, false);
    assert!(matches!(
        app.pending_editor_selection,
        Some(EditorSelection::PreserveFocus(_))
    ));
    let output = context.run_ui(Default::default(), |ui| {
        app.show_editor(ui);
    });
    assert_eq!(context.memory(|memory| memory.focused()), focused);
    assert!(!output.viewport_output.values().any(|output| {
        output
            .commands
            .iter()
            .any(|command| matches!(command, egui::ViewportCommand::Focus))
    }));
    output.drop_without_applying_deltas();
}
use crate::asset::AssetThumbnailResult;
use crate::completion_edit::{
    CompletionApplication, SnippetExpansion, expand_lsp_snippet, prepare_completion_application,
};
use crate::settings::InterfaceTheme;

#[test]
fn preview_message_group_is_centered_for_narrow_and_wide_panes() {
    for width in [120.0, 400.0, 900.0] {
        let bounds = Rect::from_min_size(Pos2::new(37.0, 81.0), Vec2::new(width, 300.0));
        for text in [Vec2::new(70.0, 16.0), Vec2::new(70.0, 48.0)] {
            for spinner in [0.0, 18.0] {
                let (icon, label) = preview_message_rects(bounds, text, spinner, 8.0);
                let group = if spinner > 0.0 {
                    icon.union(label)
                } else {
                    label
                };
                assert_eq!(group.center(), bounds.center());
                assert_eq!(label.center().y, bounds.center().y);
                assert!(bounds.contains_rect(group));
            }
        }
    }
}

#[test]
fn compile_status_only_matches_the_designated_entry() {
    let root = Path::new("/workspace");
    let entry = root.join("chapters/main.typ");
    for reported in ["/chapters/main.typ", "/workspace/chapters/main.typ"] {
        assert!(tinymist_status_matches_entry(reported, &entry, root));
    }
    for reported in ["", "/other.typ", "/elsewhere/chapters/main.typ"] {
        assert!(!tinymist_status_matches_entry(reported, &entry, root));
    }
}

#[test]
fn explorer_header_text_stays_left_aligned_as_the_panel_grows() {
    let mut positions = Vec::new();
    for width in [180.0, 380.0] {
        let context = egui::Context::default();
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 180.0))),
                ..Default::default()
            },
            |ui| {
                explorer_section(ui, "left-title", "Files", true, 60.0, |ui| {
                    ui.label("body");
                })
            },
        );
        let text = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Files" => Some(text.pos.x),
                _ => None,
            })
            .expect("painted section title");
        assert!(text < 60.0, "title must stay beside the disclosure arrow");
        positions.push(text);
        output.textures_delta.clear();
    }
    assert_eq!(positions[0], positions[1]);
}

#[test]
fn left_aligned_explorer_header_keeps_its_full_width_click_target() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let mut harness = Harness::builder()
        .with_size(Vec2::new(350.0, 200.0))
        .build_ui(|ui| {
            explorer_section(ui, "wide-click-title", "Files", true, 60.0, |ui| {
                ui.label("Visible body");
            });
        });
    harness.run();
    let header = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Files")
        .rect();
    assert!(header.width() > 250.0);
    let pos = header.right_center() - Vec2::new(4.0, 0.0);
    harness.event(egui::Event::PointerMoved(pos));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.run();
    assert!(harness.query_by_label("Visible body").is_none());
}

#[test]
fn status_bar_displays_preview_completion_text_and_duration() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.preview.status = PreviewStatus::Ready(Duration::from_millis(18));
    let mut harness = Harness::builder()
        .with_size(Vec2::new(900.0, 80.0))
        .build_ui_state(
            |ui, app: &mut EditorApp| {
                app.show_status_bar(ui);
            },
            app,
        );
    harness.run();
    harness.get_by_label("Preview ready in 18 ms");
}

#[test]
fn status_bar_pins_message_to_the_left_edge_and_metrics_to_the_right() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.preview.status = PreviewStatus::Ready(Duration::from_millis(18));
    *app.document_mut() = DocumentSession::new(
        app.document().key().owner,
        "hello".to_owned(),
        DocumentKind::Typst,
    );
    let width = 900.0;
    let mut harness = Harness::builder()
        .with_size(Vec2::new(width, 80.0))
        .build_ui_state(
            |ui, app: &mut EditorApp| {
                app.show_status_bar(ui);
            },
            app,
        );
    harness.run();
    let message = harness.get_by_label("Preview ready in 18 ms").rect();
    let counts = harness.get_by_label("1 lines · 5 chars").rect();
    assert!(
        message.left() > 16.0 && message.left() < 40.0,
        "message must follow the leading icon at the far left: {message:?}"
    );
    assert!(
        counts.right() > width - 40.0,
        "document metrics must stay pinned to the right edge: {counts:?}"
    );
    assert!(
        message.right() < counts.left(),
        "left-aligned message and right-aligned metrics must not overlap"
    );
}

#[test]
fn file_open_and_save_report_successful_actions() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("notes.txt");
    fs::write(&path, "hello").unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.snapshot_scene = None;
    assert!(app.load_path(path.clone()));
    assert!(
        app.notice
            .as_ref()
            .unwrap()
            .message
            .starts_with("Opened notes.txt in ")
    );
    assert!(app.save_to(path, &context));
    app.finish_save_for_test(&context);
    assert!(
        app.notice
            .as_ref()
            .unwrap()
            .message
            .starts_with("Saved notes.txt in ")
    );
}

#[test]
fn status_bar_shares_one_message_and_preserves_history() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.preview.status = PreviewStatus::Ready(Duration::from_millis(18));
    app.record_status_transition();
    app.notice = Some(Notice {
        message: "Saved test.typ in 2 ms".to_owned(),
        kind: NoticeKind::Success,
    });
    app.record_notice_transition();
    assert_eq!(
        app.status_log.front().unwrap().detail,
        "Saved test.typ in 2 ms"
    );
    app.preview.status = PreviewStatus::Ready(Duration::from_millis(25));
    app.record_status_transition();
    app.record_notice_transition();
    assert_eq!(
        app.status_log.front().unwrap().detail,
        "Preview ready in 25 ms"
    );
    assert!(
        app.status_log
            .iter()
            .any(|entry| entry.detail == "Saved test.typ in 2 ms")
    );
    let mut harness = Harness::builder()
        .with_size(Vec2::new(900.0, 80.0))
        .build_ui_state(
            |ui, app: &mut EditorApp| {
                app.show_status_bar(ui);
            },
            app,
        );
    harness.run();
    harness.get_by_label("Preview ready in 25 ms");
    assert!(harness.query_by_label("Saved test.typ in 2 ms").is_none());
}

#[test]
fn status_bar_keeps_repeated_actions_visible_during_preview_updates() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().to_owned());
    let message = "Converted to inline math";
    app.report_action(NoticeKind::Success, message);
    app.report_action(NoticeKind::Success, message);
    let expires = app.recent_action.as_ref().unwrap().expires;
    app.preview.status = PreviewStatus::Ready(Duration::from_millis(25));
    app.record_status_transition();
    app.record_notice_transition();
    assert_eq!(
        app.status_log
            .iter()
            .filter(|entry| entry.detail == message)
            .count(),
        2
    );
    assert_eq!(app.status_message(expires).0, "Preview ready in 25 ms");

    let mut harness = Harness::builder()
        .with_size(Vec2::new(900.0, 80.0))
        .build_ui_state(
            |ui, app: &mut EditorApp| {
                app.show_status_bar(ui);
            },
            app,
        );
    harness.run();
    harness.get_by_label(message);
    assert!(harness.query_by_label("Preview ready in 25 ms").is_none());
}

#[test]
fn subsystem_failures_reach_the_status_bar_with_no_open_tabs() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().to_owned());
    app.finish_close_tab(&context);
    app.activity.index_error = Some("Could not read project files".into());
    app.record_activity_failures();
    app.record_activity_failures();

    let message = "Project index · Could not read project files";
    assert_eq!(
        app.status_log
            .iter()
            .filter(|entry| entry.detail == message)
            .count(),
        1
    );
    let mut harness = Harness::builder()
        .with_size(Vec2::new(900.0, 80.0))
        .build_ui_state(
            |ui, app: &mut EditorApp| {
                app.show_status_bar(ui);
            },
            app,
        );
    harness.run();
    harness.get_by_label(message);
}

#[test]
fn status_bar_reports_closing_the_last_tab() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().to_owned());
    let name = app.document().name();
    app.finish_close_tab(&context);
    let expires = app.recent_action.as_ref().unwrap().expires;
    assert_eq!(
        app.status_message(expires).0,
        "Workspace ready · no open tabs"
    );

    let mut harness = Harness::builder()
        .with_size(Vec2::new(900.0, 80.0))
        .build_ui_state(
            |ui, app: &mut EditorApp| {
                app.show_status_bar(ui);
            },
            app,
        );
    harness.run();
    harness.get_by_label(&format!("Closed {name}"));
}

#[test]
fn explicit_source_jump_does_not_reveal_the_previous_caret_fold() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    let source = "#let f() = {\n  αβ\n}\ntail Ω";
    *app.document_mut() =
        DocumentSession::new(app.document().key().owner, source, DocumentKind::Typst);
    app.settings.line_numbers = true;
    app.snapshot_scene = None;
    context
        .run_ui(Default::default(), |ui| app.show_editor(ui))
        .drop_without_applying_deltas();
    app.folding_mut().toggle(0);
    let old = source[..source.find("αβ").unwrap()].chars().count();
    let target = source[..source.find("tail").unwrap()].chars().count();
    let id = source_editor_id(&context);
    let mut state = egui::text_edit::TextEditState::load(&context, id).unwrap();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(old))));
    state.store(&context, id);
    // This is the same queued source selection used by preview/file links.
    app.pending_editor_selection = Some(EditorSelection::Focus(target..target));
    let mut requested_native_focus = false;
    for _ in 0..2 {
        let output = context.run_ui(Default::default(), |ui| app.show_editor(ui));
        requested_native_focus |= output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .any(|command| matches!(command, egui::ViewportCommand::Focus));
        output.drop_without_applying_deltas();
        assert!(app.folding().is_collapsed(0));
        let state = egui::text_edit::TextEditState::load(&context, id).unwrap();
        assert_eq!(state.cursor.char_range().unwrap().primary.index.0, target);
    }
    assert!(
        requested_native_focus,
        "source navigation must reclaim keyboard ownership from the native preview"
    );
    assert_eq!(context.memory(|memory| memory.focused()), Some(id));
    app.pending_editor_selection = Some(EditorSelection::Focus(old..old));
    context
        .run_ui(Default::default(), |ui| app.show_editor(ui))
        .drop_without_applying_deltas();
    assert!(
        !app.folding().is_collapsed(0),
        "a jump into the fold reveals it"
    );
}

#[test]
fn clicking_a_control_retires_its_tooltip_and_suppresses_stationary_reopen() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let mut harness = Harness::builder().build_ui_state(
        |ui, state: &mut (Rect, egui::Context)| {
            let response = ui.button("Open controls");
            *state = (response.rect, ui.ctx().clone());
            native_hover_text(response, "Show controls");
        },
        (Rect::ZERO, egui::Context::default()),
    );
    harness.run_steps(3);
    let (rect, context) = harness.state().clone();
    let id = native_hover_tooltip_id(&context);
    context.data_mut(|data| {
        data.insert_temp(
            id,
            HoverTooltipOverlay {
                origin: rect,
                anchor: rect.left_bottom(),
                detail: Arc::from("Show controls"),
                kind: crate::app::tooltips::TooltipKind::Markdown,
                opacity: 1.0,
            },
        )
    });
    harness.get_by_label("Open controls").click();
    harness.run_steps(3);
    assert!(
        context
            .data(|data| data.get_temp::<HoverTooltipOverlay>(id))
            .is_none()
    );
    assert!(native_tooltip_handoff_blocks(&context, rect));
}

#[test]
fn retained_tooltip_survives_lifecycle_cleanup_after_leaving_source_token() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    context.set_embed_viewports(false);
    let app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    let id = native_hover_tooltip_id(&context);
    context.data_mut(|data| {
        data.insert_temp(
            id,
            HoverTooltipOverlay {
                origin: Rect::from_min_size(Pos2::ZERO, Vec2::splat(20.0)),
                anchor: Pos2::new(0.0, 30.0),
                detail: Arc::from("Retained documentation"),
                kind: crate::app::tooltips::TooltipKind::Markdown,
                opacity: 1.0,
            },
        )
    });
    let output = context.run_ui(Default::default(), |ui| {
        ChildViewHost::show_deferred(
            ui.ctx(),
            &app.captures,
            ChildViewSpec::tooltip(
                "diagnostic-tooltip-overlay",
                "tooltip",
                Pos2::new(0.0, 30.0),
                Vec2::new(200.0, 100.0),
                false,
                "diagnostic",
            ),
            ui.ctx().theme(),
            ui.style(),
            |_, _| {},
        );
        assert!(app.editor_hover.is_none());
        app.reconcile_child_view_lifecycles(ui.ctx());
    });
    let child = scoped_child_viewport_id(&context, "diagnostic-tooltip-overlay");
    assert!(
        !output.viewport_output[&child]
            .commands
            .iter()
            .any(|command| matches!(command, egui::ViewportCommand::Close))
    );
    output.drop_without_applying_deltas();
}

#[test]
fn deterministic_tooltip_scene_survives_lifecycle_cleanup() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    context.set_embed_viewports(false);
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.snapshot_scene = Some(UiSnapshotScene::FunctionTooltip);

    let output = context.run_ui(Default::default(), |ui| {
        ChildViewHost::show_deferred(
            ui.ctx(),
            &app.captures,
            ChildViewSpec::tooltip(
                "diagnostic-tooltip-overlay",
                "tooltip",
                Pos2::new(0.0, 30.0),
                Vec2::new(200.0, 100.0),
                true,
                "diagnostic",
            ),
            ui.ctx().theme(),
            ui.style(),
            |_, _| {},
        );
        app.reconcile_child_view_lifecycles(ui.ctx());
    });
    let child = scoped_child_viewport_id(&context, "diagnostic-tooltip-overlay");
    assert!(
        !output.viewport_output[&child]
            .commands
            .iter()
            .any(|command| matches!(command, egui::ViewportCommand::Close))
    );
    output.drop_without_applying_deltas();
}

#[test]
fn dormant_host_rejects_document_jobs_but_delivers_commands_and_dialog_completions() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    context.set_embed_viewports(false);
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    let frame = eframe::Frame::_new_kittest();
    let mut raw = egui::RawInput::default();
    raw.viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .focused = Some(false);
    for _ in 0..20 {
        app.schedule_compile_now();
        app.schedule_project_index();
        app.reset_document_services();
        app.restart_tinymist();
        let _ = context.run_logic(&raw, |ctx| app.hidden_host_logic(ctx, Some(&frame)));
        assert!(app.compile_deadline.is_none());
        assert!(!app.project_index_deadline.is_pending());
        assert!(!app.project_index_job.is_running());
        assert!(!app.workspace_service.is_running());
        assert!(app.tinymist_sync.generation().is_none());
    }
    app.pending_tool_picker = Some(PendingDialog::new(ToolPickerTarget::UiFont, async { None }));
    app.enqueue_native_menu_command(AppCommand::Settings);
    let output = context.run_logic(&raw, |ctx| app.hidden_host_logic(ctx, Some(&frame)));
    assert!(app.pending_tool_picker.is_none());
    assert!(app.settings_visible);
    assert!(!app.needs_visible_window());
    let settings_id = scoped_child_viewport_id(&context, "tiptoptyp-settings");
    assert!(
        output.viewport_commands[&settings_id]
            .iter()
            .any(|command| matches!(command, egui::ViewportCommand::Visible(true)))
    );
    assert!(
        !output
            .viewport_commands
            .contains_key(&egui::ViewportId::ROOT)
    );
    app.enqueue_native_menu_command(AppCommand::New);
    let _ = context.run_logic(&raw, |ctx| app.hidden_host_logic(ctx, Some(&frame)));
    assert!(app.needs_visible_window());
    app.schedule_compile_now();
    app.reset_document_services();
    assert!(
        app.compile_deadline.is_none(),
        "resumption waits for queued replacement"
    );
    assert!(app.tinymist_sync.generation().is_none());
}

#[test]
fn dormant_host_does_not_replay_keyboard_input_from_the_closed_document() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    context.set_embed_viewports(false);
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    let frame = eframe::Frame::_new_kittest();
    let mut raw = egui::RawInput::default();
    raw.events.push(egui::Event::Key {
        key: egui::Key::N,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    });
    let mut output = context.run_ui(raw, |ui| app.hidden_host_ui(ui.ctx(), Some(&frame)));
    output.textures_delta.clear();
    assert!(!app.needs_visible_window());
    assert!(app.tinymist_sync.generation().is_none());
    assert!(app.compile_deadline.is_none());
}

#[test]
fn closing_retained_root_clears_discarded_buffer_autosave_and_old_receipts() {
    let mut document = DocumentSession::new(
        tiptoptyp_core::document::WindowSessionId::new(7),
        "saved",
        DocumentKind::Typst,
    );
    document
        .replace_loaded(
            "saved".into(),
            PathBuf::from("/closed.typ"),
            DocumentKind::Typst,
            None,
        )
        .unwrap();
    document.edit(CCursorRange::default(), |source| {
        source.push_str(" discarded")
    });
    let old_key = document.key();
    let old_save = document
        .prepare_save(PathBuf::from("/closed.typ"), DocumentKind::Typst)
        .unwrap();
    let mut deadline = Some(Instant::now());
    assert!(document.is_dirty());
    reset_untitled_buffer(&mut document, &mut deadline, DocumentKind::Typst);
    assert_eq!(document.source(), "");
    assert!(!document.is_dirty());
    assert!(document.path().is_none());
    assert!(deadline.is_none());
    assert_eq!(document.key().owner, old_key.owner);
    assert_ne!(document.key().epoch, old_key.epoch);
    assert!(document.record_save(old_save.committed(123)).is_err());
    assert_eq!(document.history_availability(), (false, false));
}

#[test]
fn paused_preview_is_static_but_loading_animates() {
    let context = egui::Context::default();
    let paint = |paused| {
        context.run_ui(egui::RawInput::default(), |ui| {
            show_preview_transition(ui, paused, true)
        })
    };
    for _ in 0..10 {
        paint(true).drop_without_applying_deltas();
    }
    assert!(
        !context.has_requested_repaint(),
        "a paused preview must not animate indefinitely"
    );
    paint(false).drop_without_applying_deltas();
    assert!(
        context.has_requested_repaint(),
        "real loading keeps its progress indicator"
    );
}

fn completion_item(insert_text: &str) -> CompletionItem {
    CompletionItem {
        origin: crate::lsp::protocol::CompletionOrigin::LanguageServer,
        label: insert_text.to_owned(),
        detail: None,
        documentation: None,
        filter_text: None,
        sort_text: None,
        insert_text: insert_text.to_owned(),
        insert_text_is_snippet: false,
        text_edit: None,
        additional_text_edits: Vec::new(),
    }
}

#[test]
fn borrowed_popup_payload_does_not_copy_documentation_on_repaint() {
    let root = tempfile::tempdir().unwrap();
    let mut app = EditorApp::dormant_for_tests(&egui::Context::default(), root.path().into());
    let mut item = completion_item("alpha");
    item.documentation = Some("d".repeat(1024 * 1024));
    app.editor_completion = Some(EditorCompletionState {
        key: app.document().key(),
        provenance: CompletionProvenance::Local,
        version: 0,
        cursor: 0,
        source_cursor: 0,
        anchor: Rect::from_min_size(Pos2::new(40.0, 40.0), Vec2::splat(12.0)),
        explicit: true,
        is_incomplete: false,
        selected: 0,
        items: vec![item],
        all_items: vec![],
        source: String::new(),
    });
    let mut harness = egui_kittest::Harness::builder()
        .with_size(Vec2::new(700.0, 500.0))
        .build_ui_state(
            |ui, app: &mut EditorApp| app.show_editor_completion_popup(ui.ctx(), ui.max_rect()),
            app,
        );
    harness.run_steps(5);
    use egui_kittest::kittest::Queryable as _;
    harness.get_by_label("alpha · Language server");
    let (_, bytes) = crate::test_allocations::allocated(|| harness.run_steps(1));
    assert!(bytes < 1024 * 1024, "repainting allocated {bytes} bytes");
}

fn run_shortcut<T>(
    modifiers: Modifiers,
    key: egui::Key,
    mut consume: impl FnMut(&mut egui::InputState) -> T,
) -> T {
    let context = egui::Context::default();
    let mut result = None;
    context
        .run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            },
            |ui| {
                result = Some(ui.ctx().input_mut(&mut consume));
            },
        )
        .drop_without_applying_deltas();
    result.expect("shortcut resolver should run")
}

#[test]
fn shared_menu_geometry_contains_all_rows_and_frame_margins() {
    let context = egui::Context::default();
    theme::configure_styles(&context);
    context
        .run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 1000.0))),
                ..Default::default()
            },
            |ui| {
                for menu in [CommandMenu::File, CommandMenu::Edit, CommandMenu::View] {
                    let size = command_popup_size(menu, ui.style());
                    let frame = theme::menu_card_frame(ui.style());
                    let margin = frame.total_margin().sum();
                    let mut child = ui.new_child(
                        egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)),
                    );
                    let response = frame.show(&mut child, |ui| {
                        ui.set_width(size.x - margin.x);
                        show_command_popup_ui(
                            ui,
                            menu,
                            CommandAvailability {
                                empty_workspace: false,
                                can_undo: true,
                                can_redo: true,
                                can_redo_alternate: false,
                                saved_document: true,
                                typesetting_document: true,
                                autofix_document: true,
                                tex_quick_fix: true,
                                tex_file_refactor: true,
                                source_preview: true,
                                printable_pdf: true,
                                interactive_preview: true,
                                new_table: true,
                                edit_table: true,
                                source_read_only: false,
                            },
                            &ShortcutBindings::current_defaults(),
                            &mut None,
                        );
                    });
                    assert!(
                        response.response.rect.height() <= size.y,
                        "{menu:?}: {} > {}",
                        response.response.rect.height(),
                        size.y
                    );
                }
            },
        )
        .drop_without_applying_deltas();
}

#[test]
fn reused_menu_area_grows_from_file_to_edit_without_retaining_scroll_clipping() {
    let context = egui::Context::default();
    theme::configure_styles(&context);
    for (generation, menu) in [CommandMenu::File, CommandMenu::Edit]
        .into_iter()
        .enumerate()
    {
        for _ in 0..3 {
            context
                .run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(1000.0))),
                        ..Default::default()
                    },
                    |ui| {
                        let size = command_popup_size(menu, ui.style());
                        let frame = theme::menu_card_frame(ui.style());
                        let content_size = frame_content_size(size, frame.total_margin().sum());
                        egui::Area::new(egui::Id::new("reused-menu"))
                            .fixed_pos(Pos2::ZERO)
                            .show(ui.ctx(), |ui| {
                                frame.show(ui, |ui| {
                                    let result = show_popup_contents(
                                        ui,
                                        content_size,
                                        generation as u64,
                                        |ui| {
                                            show_command_popup_ui(
                                                ui,
                                                menu,
                                                CommandAvailability {
                                                    empty_workspace: false,
                                                    can_undo: true,
                                                    can_redo: true,
                                                    can_redo_alternate: false,
                                                    saved_document: true,
                                                    typesetting_document: true,
                                                    autofix_document: true,
                                                    tex_quick_fix: true,
                                                    tex_file_refactor: true,
                                                    source_preview: true,
                                                    printable_pdf: true,
                                                    interactive_preview: true,
                                                    new_table: true,
                                                    edit_table: true,
                                                    source_read_only: false,
                                                },
                                                &ShortcutBindings::current_defaults(),
                                                &mut None,
                                            );
                                        },
                                    );
                                    assert!(
                                        result.content_size.y <= result.inner_rect.height(),
                                        "{menu:?}: content {} exceeds visible {}",
                                        result.content_size.y,
                                        result.inner_rect.height()
                                    );
                                });
                            });
                    },
                )
                .drop_without_applying_deltas();
        }
    }
}

#[test]
fn context_menu_sizes_include_every_action_and_separator() {
    let context = egui::Context::default();
    theme::configure_styles(&context);
    context
        .run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(1000.0))),
                ..Default::default()
            },
            |ui| {
                let frame = theme::menu_card_frame(ui.style());
                for is_file in [false, true] {
                    let size = workspace_context_menu_size(is_file, ui.style());
                    let mut child = ui.new_child(
                        egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)),
                    );
                    let result = frame.show(&mut child, |ui| {
                        show_workspace_popup_ui(
                            ui,
                            Path::new("/workspace/main.typ"),
                            is_file,
                            false,
                            true,
                            &mut None,
                        );
                    });
                    assert!(result.response.rect.height() <= size.y);
                }
                for can_format in [false, true] {
                    for link in [None, Some("https://example.invalid")] {
                        let size = sized_editor_menu(ui, link.is_some(), false, None, can_format);
                        let mut child = ui.new_child(
                            egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)),
                        );
                        let result = frame.show(&mut child, |ui| {
                            show_editor_context_menu_ui(
                                ui,
                                EditorContextMenuOptions {
                                    diagnostic_fix: None,
                                    can_undo: true,
                                    can_redo: true,
                                    has_selection: true,
                                    can_format,
                                    can_sync_preview: true,
                                    link,
                                    table: None,
                                    math: None,
                                    liquid_selection: None,
                                    refactor: None,
                                },
                                &ShortcutBindings::current_defaults(),
                                &mut None,
                            );
                        });
                        assert!(result.response.rect.height() <= size.y);
                    }
                }
            },
        )
        .drop_without_applying_deltas();
}

#[test]
fn drops_are_routed_by_visible_clipped_regions_and_folder_rows() {
    let context = egui::Context::default();
    for (pointer, expected) in [
        (
            Pos2::new(40.0, 40.0),
            Some(FileDropTarget::Folder(PathBuf::from("/root/chapter"))),
        ),
        (Pos2::new(220.0, 40.0), Some(FileDropTarget::Editor)),
        (Pos2::new(390.0, 40.0), None),
    ] {
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 200.0))),
                    events: vec![egui::Event::PointerMoved(pointer)],
                    ..Default::default()
                },
                |ui| {
                    let id = viewport_scoped_id(ui.ctx(), "file-drop-target");
                    ui.ctx().data_mut(|data| data.remove::<FileDropTarget>(id));
                    offer_file_drop_target(
                        ui,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(150.0, 150.0)),
                        FileDropTarget::Folder(PathBuf::from("/root")),
                    );
                    let mut row_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(Rect::from_min_max(Pos2::ZERO, Pos2::new(150.0, 150.0))),
                    );
                    row_ui.set_clip_rect(row_ui.max_rect());
                    offer_folder_row_drop(
                        &row_ui,
                        Rect::from_min_max(Pos2::new(20.0, 30.0), Pos2::new(150.0, 50.0)),
                        Path::new("/root/chapter"),
                    );
                    offer_file_drop_target(
                        ui,
                        Rect::from_min_max(Pos2::new(150.0, 0.0), Pos2::new(300.0, 150.0)),
                        FileDropTarget::Editor,
                    );
                    assert_eq!(
                        ui.ctx().data(|data| data.get_temp::<FileDropTarget>(id)),
                        expected
                    );
                },
            )
            .drop_without_applying_deltas();
    }
}

#[test]
fn file_drop_target_survives_the_os_drop_frame() {
    let context = egui::Context::default();
    let id = viewport_scoped_id(&context, "file-drop-target");
    context
        .run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 120.0))),
                events: vec![egui::Event::PointerMoved(Pos2::new(40.0, 40.0))],
                hovered_files: vec![egui::HoveredFile {
                    path: Some(PathBuf::from("/source/file.typ")),
                    ..Default::default()
                }],
                ..Default::default()
            },
            |ui| {
                offer_file_drop_target(
                    ui,
                    Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 100.0)),
                    FileDropTarget::Folder(PathBuf::from("/workspace")),
                );
            },
        )
        .drop_without_applying_deltas();
    context.data_mut(|data| data.remove::<FileDropTarget>(id));
    assert_eq!(
        context.data(|data| data
            .get_temp::<RememberedFileDropTarget>(id)
            .map(|target| target.target)),
        Some(FileDropTarget::Folder(PathBuf::from("/workspace")))
    );
}

#[test]
fn file_drop_hint_requires_a_file_drag_over_the_explorer() {
    let context = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 100.0));
    context
        .run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 120.0))),
                events: vec![egui::Event::PointerMoved(Pos2::new(40.0, 40.0))],
                hovered_files: vec![egui::HoveredFile {
                    path: Some(PathBuf::from("/source/file.typ")),
                    ..Default::default()
                }],
                ..Default::default()
            },
            |_| {},
        )
        .drop_without_applying_deltas();
    assert!(file_drag_hovered_over(&context, rect));

    context
        .run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 120.0))),
                events: vec![egui::Event::PointerMoved(Pos2::new(140.0, 40.0))],
                hovered_files: vec![egui::HoveredFile {
                    path: Some(PathBuf::from("/source/file.typ")),
                    ..Default::default()
                }],
                ..Default::default()
            },
            |_| {},
        )
        .drop_without_applying_deltas();
    assert!(!file_drag_hovered_over(&context, rect));

    context
        .run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 120.0))),
                events: vec![egui::Event::PointerMoved(Pos2::new(40.0, 40.0))],
                ..Default::default()
            },
            |_| {},
        )
        .drop_without_applying_deltas();
    assert!(!file_drag_hovered_over(&context, rect));
}

#[test]
fn every_shared_menu_command_is_present_and_routes_from_the_popup() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    for menu in [CommandMenu::File, CommandMenu::Edit, CommandMenu::View] {
        for expected in command_specs(menu) {
            let shortcuts = ShortcutBindings::current_defaults();
            let label_context = egui::Context::default();
            label_context.set_os(egui::os::OperatingSystem::Nix);
            label_context
                .run_ui(egui::RawInput::default(), |_| {})
                .drop_without_applying_deltas();
            let label = format!(
                "{} {}",
                expected.title,
                shortcuts
                    .egui(expected.shortcut_action)
                    .map(|shortcut| label_context.format_shortcut(&shortcut))
                    .unwrap_or_default()
            );
            let mut harness = Harness::builder()
                .with_size(Vec2::new(450.0, 800.0))
                .build_ui_state(
                    move |ui, action| {
                        show_command_popup_ui(
                            ui,
                            menu,
                            CommandAvailability {
                                can_undo: true,
                                can_redo: true,
                                can_redo_alternate: true,
                                saved_document: true,
                                typesetting_document: true,
                                autofix_document: true,
                                tex_quick_fix: true,
                                tex_file_refactor: true,
                                source_preview: true,
                                printable_pdf: true,
                                interactive_preview: true,
                                empty_workspace: false,
                                new_table: true,
                                edit_table: true,
                                source_read_only: false,
                            },
                            &shortcuts,
                            action,
                        );
                    },
                    None::<AppPopupAction>,
                );
            harness.run();
            harness.get_by_label(&label).click();
            harness.run();
            assert!(
                matches!(harness.state(), Some(AppPopupAction::Command(actual)) if *actual == expected.command),
                "{}",
                expected.title
            );
        }
    }
}

#[test]
fn ready_asset_card_has_only_the_image_and_exact_image_margins() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let mut harness = Harness::builder()
        .with_size(Vec2::new(400.0, 300.0))
        .build_ui(|ui| {
            let texture = ui.ctx().load_texture(
                "asset-card-test",
                ColorImage::filled([100, 60], Color32::RED),
                TextureOptions::LINEAR,
            );
            let content = AssetHoverContent::Ready {
                texture,
                source_size: [100, 60],
            };
            assert_eq!(
                asset_hover_card_size(&content, Vec2::new(800.0, 600.0), Vec2::splat(16.0), 8.0),
                Vec2::new(116.0, 76.0)
            );
            show_asset_hover_contents(
                ui,
                Path::new("picture.png"),
                DocumentKind::Image,
                &content,
                Vec2::new(100.0, 60.0),
            );
        });
    harness.run();
    assert!(harness.query_by_label("picture.png").is_none());
    assert!(harness.query_by_label_contains("100 × 60").is_none());
}

#[test]
fn completion_trigger_accepts_typing_and_plain_deletion_only() {
    assert!(completion_requested_after_events(&[egui::Event::Text(
        "hea".to_owned()
    )]));
    assert!(completion_requested_after_events(&[egui::Event::Text(
        ".".to_owned()
    )]));
    assert!(completion_requested_after_events(&[egui::Event::Text(
        " ".to_owned()
    )]));
    assert!(completion_requested_after_events(&[egui::Event::Key {
        key: egui::Key::Backspace,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]));
    assert!(!completion_requested_after_events(&[egui::Event::Key {
        key: egui::Key::Backspace,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }]));
}

#[test]
fn child_viewports_and_input_are_owned_by_each_document_window() {
    let context = egui::Context::default();
    let first = egui::ViewportId::ROOT;
    let second = egui::ViewportId::from_hash_of("second-editor");
    for salt in ["tiptoptyp-popup-overlay", "tiptoptyp-shortcuts"] {
        let first_child = egui::ViewportId::from_hash_of((first, salt));
        let second_child = egui::ViewportId::from_hash_of((second, salt));
        assert_ne!(first_child, second_child);
        for (owner, expected) in [(first, first), (second, second_child)] {
            let mut input = egui::RawInput {
                viewport_id: owner,
                ..Default::default()
            };
            input.viewports.entry(owner).or_default().focused = Some(false);
            input.viewports.entry(second_child).or_default().focused = Some(true);
            context
                .run_ui(input, |ui| {
                    assert_eq!(focused_input_viewport(ui.ctx()), expected);
                    assert_eq!(owns_focused_input_viewport(ui.ctx()), owner == second);
                    assert_eq!(
                        scoped_child_viewport_id(ui.ctx(), salt),
                        if owner == first {
                            first_child
                        } else {
                            second_child
                        }
                    );
                })
                .drop_without_applying_deltas();
        }
    }
}

#[test]
fn focused_viewport_and_standard_text_edit_commands_are_explicit() {
    let context = egui::Context::default();
    let child = scoped_child_viewport_id(&context, "tiptoptyp-shortcuts");
    assert_ne!(
        child,
        scoped_child_viewport_id(&context, "tiptoptyp-settings")
    );
    let mut input = egui::RawInput::default();
    input
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .focused = Some(false);
    input.viewports.entry(child).or_default().focused = Some(true);
    context
        .run_ui(input, |ui| {
            assert_eq!(focused_input_viewport(ui.ctx()), child);
        })
        .drop_without_applying_deltas();

    let context = egui::Context::default();
    let sibling_document = egui::ViewportId::from_hash_of("other-document");
    let mut input = egui::RawInput::default();
    input
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .focused = Some(false);
    input.viewports.entry(sibling_document).or_default().focused = Some(true);
    context
        .run_ui(input, |ui| {
            assert_eq!(focused_input_viewport(ui.ctx()), egui::ViewportId::ROOT);
        })
        .drop_without_applying_deltas();

    assert_eq!(
        standard_text_edit_shortcut(AppCommand::Undo),
        Some(KeyboardShortcut::new(Modifiers::COMMAND, egui::Key::Z))
    );
    assert_eq!(
        standard_text_edit_shortcut(AppCommand::Redo),
        Some(KeyboardShortcut::new(
            Modifiers::COMMAND | Modifiers::SHIFT,
            egui::Key::Z,
        ))
    );
    assert_eq!(
        standard_text_edit_shortcut(AppCommand::SelectAll),
        Some(KeyboardShortcut::new(Modifiers::COMMAND, egui::Key::A))
    );
    assert_eq!(standard_text_edit_shortcut(AppCommand::Copy), None);
}

#[test]
fn native_menu_commands_cannot_reach_the_document_behind_settings() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    context.set_embed_viewports(false);
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    app.settings_visible = true;
    let child = scoped_child_viewport_id(&context, "tiptoptyp-settings");
    let registration = context.run_ui(egui::RawInput::default(), |ui| {
        app.show_settings_window(ui.ctx(), None);
    });
    let callback = registration.viewport_output[&child]
        .viewport_ui_cb
        .clone()
        .unwrap();
    registration.drop_without_applying_deltas();
    let repaint_requests = Arc::new(Mutex::new(Vec::new()));
    let recorded = repaint_requests.clone();
    context.set_request_repaint_callback(move |request| {
        recorded.lock().unwrap().push(request.viewport_id);
    });
    let tabs = app.tabs.len();
    let panel = app.bottom_panel.selected();
    for command in [AppCommand::New, AppCommand::Panel, AppCommand::Format] {
        app.queued_native_menu_commands.push(command);
    }
    let mut input = egui::RawInput::default();
    input
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .focused = Some(false);
    input.viewports.entry(child).or_default().focused = Some(true);
    context
        .run_ui(input, |ui| app.process_native_menu_commands(ui.ctx(), None))
        .drop_without_applying_deltas();
    assert_eq!(app.tabs.len(), tabs);
    assert_eq!(app.bottom_panel.selected(), panel);
    assert!(app.queued_native_menu_commands.pop().is_none());

    // Run the independently scheduled child to idle before proving that a
    // new native command wakes it, rather than inheriting its creation repaint.
    for frame in 0..10 {
        let mut raw = egui::RawInput {
            viewport_id: child,
            time: Some(f64::from(frame) / 60.0),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 500.0))),
            ..Default::default()
        };
        raw.viewports.insert(
            child,
            egui::ViewportInfo {
                parent: Some(egui::ViewportId::ROOT),
                focused: Some(true),
                ..Default::default()
            },
        );
        context
            .run_ui(raw, |ui| callback(ui))
            .drop_without_applying_deltas();
    }
    assert!(
        !context.has_requested_repaint_for(&child),
        "Settings fixture must be idle"
    );
    // Gaining child focus scheduled its parent too. Drain egui's two-pass
    // repaint request before treating callback history as a fresh wake signal.
    for _ in 0..2 {
        context
            .run_ui(egui::RawInput::default(), |_| {})
            .drop_without_applying_deltas();
    }
    assert!(
        !context.has_requested_repaint_for(&egui::ViewportId::ROOT),
        "the document owner must start idle too"
    );
    repaint_requests.lock().unwrap().clear();
    app.queued_native_menu_commands.push(AppCommand::CloseTab);
    let mut input = egui::RawInput::default();
    input
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .focused = Some(false);
    input.viewports.entry(child).or_default().focused = Some(true);
    context
        .run_ui(input, |ui| app.process_native_menu_commands(ui.ctx(), None))
        .drop_without_applying_deltas();
    assert!(
        !app.settings_window.lock().unwrap().has_actions(),
        "native menu ownership is resolved on the child frame"
    );
    assert!(
        repaint_requests.lock().unwrap().contains(&child),
        "native menu input must wake the Settings viewport"
    );
    let owner_already_scheduled = context.has_requested_repaint_for(&egui::ViewportId::ROOT);
    repaint_requests.lock().unwrap().clear();
    let mut child_input = egui::RawInput {
        viewport_id: child,
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 500.0))),
        ..Default::default()
    };
    child_input.viewports.insert(
        child,
        egui::ViewportInfo {
            parent: Some(egui::ViewportId::ROOT),
            focused: Some(true),
            ..Default::default()
        },
    );
    context
        .run_ui(child_input, |ui| callback(ui))
        .drop_without_applying_deltas();
    assert!(app.settings_window.lock().unwrap().has_actions());
    assert!(
        context.has_requested_repaint_for(&egui::ViewportId::ROOT),
        "a queued native close must leave its document owner scheduled"
    );
    assert!(
        owner_already_scheduled
            || repaint_requests
                .lock()
                .unwrap()
                .contains(&egui::ViewportId::ROOT),
        "an idle document owner must receive a fresh close notification"
    );
    context
        .run_ui(egui::RawInput::default(), |ui| {
            app.consume_settings_actions(ui.ctx(), None);
        })
        .drop_without_applying_deltas();
    assert!(!app.settings_visible);
    assert_eq!(app.tabs.len(), tabs);
    assert_eq!(app.bottom_panel.selected(), panel);
}

#[test]
fn semantic_clipboard_events_obey_effective_shortcuts_and_capture() {
    use crate::shortcuts::ShortcutOverrides;

    let defaults = ShortcutBindings::current_defaults();
    let mut copy = egui::InputState::default();
    copy.modifiers = Modifiers::COMMAND;
    copy.events = vec![egui::Event::Copy];
    assert!(!normalize_text_edit_shortcut_events(
        &mut copy, &defaults, false
    ));
    assert_eq!(copy.events, [egui::Event::Copy]);

    let mut capture = egui::InputState::default();
    capture.modifiers = Modifiers::COMMAND;
    capture.events = vec![egui::Event::Copy];
    assert_eq!(
        take_shortcut_capture_event(&mut capture),
        Some((egui::Key::C, Modifiers::COMMAND))
    );
    assert!(capture.events.is_empty());

    let mut overrides = ShortcutOverrides::default();
    overrides.set(ShortcutAction::Copy, None);
    let disabled = ShortcutBindings::current(&overrides);
    let mut ignored = egui::InputState::default();
    ignored.modifiers = Modifiers::COMMAND;
    ignored.events = vec![egui::Event::Copy];
    normalize_text_edit_shortcut_events(&mut ignored, &disabled, false);
    assert!(ignored.events.is_empty());

    let mut overrides = ShortcutOverrides::default();
    overrides.assign(
        ShortcutAction::Copy,
        ShortcutChord::primary(egui::Key::X),
        ShortcutPlatform::current(),
    );
    let rebound = ShortcutBindings::current(&overrides);
    let mut cut_chord = egui::InputState::default();
    cut_chord.modifiers = Modifiers::COMMAND;
    cut_chord.events = vec![egui::Event::Cut];
    normalize_text_edit_shortcut_events(&mut cut_chord, &rebound, false);
    assert!(matches!(
        cut_chord.events.as_slice(),
        [egui::Event::Key {
            key: egui::Key::X,
            pressed: true,
            modifiers,
            ..
        }] if *modifiers == Modifiers::COMMAND
    ));
}

#[test]
fn requested_paste_bypasses_rebound_primary_v_exactly_once() {
    use crate::shortcuts::ShortcutOverrides;

    let mut overrides = ShortcutOverrides::default();
    overrides.set(ShortcutAction::Paste, None);
    let shortcuts = ShortcutBindings::current(&overrides);
    let mut input = egui::InputState::default();
    input.events = vec![egui::Event::Paste("fresh".to_owned())];
    assert!(normalize_text_edit_shortcut_events(
        &mut input, &shortcuts, true
    ));
    assert_eq!(input.events, [egui::Event::Paste("fresh".to_owned())]);

    assert!(!normalize_text_edit_shortcut_events(
        &mut input, &shortcuts, false
    ));
    assert!(input.events.is_empty());
}

#[test]
fn requested_paste_admission_is_viewport_local_and_survives_multiple_frames() {
    let target = egui::ViewportId::from_hash_of("paste-target");
    let sibling = egui::ViewportId::from_hash_of("paste-sibling");
    let requested = PendingWidgetPaste::new(target, 10);

    assert!(requested.admits(target, 10));
    assert!(requested.admits(target, 14));
    assert!(requested.admits(target, 10 + WIDGET_PASTE_ADMISSION_FRAME_BUDGET));
    assert!(!requested.admits(sibling, 14));
    assert!(!requested.expired(10 + WIDGET_PASTE_ADMISSION_FRAME_BUDGET));
    assert!(requested.expired(11 + WIDGET_PASTE_ADMISSION_FRAME_BUDGET));
}

#[test]
fn disabled_text_edit_key_commands_are_removed_before_widgets() {
    let mut input = egui::InputState::default();
    input.events = vec![
        egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        },
        egui::Event::Key {
            key: egui::Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        },
        egui::Event::Text("kept".to_owned()),
    ];
    remove_unhandled_text_edit_builtin_events(&mut input);
    assert_eq!(input.events, [egui::Event::Text("kept".to_owned())]);
}

#[test]
fn completion_popup_prefers_below_then_flips_and_clamps() {
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 200.0));
    let size = Vec2::new(100.0, 60.0);
    let near_top = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(1.0, 16.0));
    assert_eq!(
        completion_popup_position(near_top, size, viewport),
        Pos2::new(20.0, near_top.bottom() + theme::SPACE.tight)
    );

    let near_bottom = Rect::from_min_size(Pos2::new(290.0, 180.0), Vec2::new(1.0, 16.0));
    assert_eq!(
        completion_popup_position(near_bottom, size, viewport),
        Pos2::new(196.0, near_bottom.top() - theme::SPACE.tight - size.y)
    );
}

#[test]
fn completion_responses_require_exact_request_and_document_identity() {
    let pending = EditorCompletionState {
        key: DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(1), 1, 12),
        provenance: CompletionProvenance::Server {
            generation: Generation(7),
            uri: "file:///project/main.typ".to_owned(),
            request_token: 41,
        },
        version: 12,
        cursor: 3,
        source_cursor: 3,
        anchor: Rect::ZERO,
        explicit: false,
        is_incomplete: false,
        selected: 0,
        items: Vec::new(),
        all_items: Vec::new(),
        source: String::new(),
    };
    assert!(completion_response_matches(
        &pending,
        Generation(7),
        "file:///project/main.typ",
        12,
        41,
        Some(Generation(7)),
        Some("file:///project/main.typ"),
        12,
    ));
    for (generation, uri, version, token, active_generation, active_uri, active_version) in [
        (
            Generation(8),
            "file:///project/main.typ",
            12,
            41,
            Some(Generation(8)),
            Some("file:///project/main.typ"),
            12,
        ),
        (
            Generation(7),
            "file:///project/other.typ",
            12,
            41,
            Some(Generation(7)),
            Some("file:///project/other.typ"),
            12,
        ),
        (
            Generation(7),
            "file:///project/main.typ",
            11,
            41,
            Some(Generation(7)),
            Some("file:///project/main.typ"),
            11,
        ),
        (
            Generation(7),
            "file:///project/main.typ",
            12,
            40,
            Some(Generation(7)),
            Some("file:///project/main.typ"),
            12,
        ),
        (
            Generation(7),
            "file:///project/main.typ",
            12,
            41,
            Some(Generation(7)),
            Some("file:///project/main.typ"),
            13,
        ),
    ] {
        assert!(!completion_response_matches(
            &pending,
            generation,
            uri,
            version,
            token,
            active_generation,
            active_uri,
            active_version,
        ));
    }
}

#[test]
fn completion_snippets_expand_placeholders_choices_and_cursor() {
    assert_eq!(
        expand_lsp_snippet("heading(${1:body}, ${2|red,blue|})$0").unwrap(),
        SnippetExpansion {
            text: "heading(body, red)".to_owned(),
            cursor: "heading(".chars().count(),
            fields: vec![(1, 8..12), (2, 14..17), (0, 18..18)],
        }
    );
    assert_eq!(
        expand_lsp_snippet(r"\$cash ${1:value}").unwrap(),
        SnippetExpansion {
            text: "$cash value".to_owned(),
            cursor: "$cash ".chars().count(),
            fields: vec![(1, 6..11), (0, 11..11)],
        }
    );
    assert_eq!(
        expand_lsp_snippet("done$0").unwrap(),
        SnippetExpansion {
            text: "done".to_owned(),
            cursor: 4,
            fields: vec![(0, 4..4)],
        }
    );
    assert!(expand_lsp_snippet("${1:unfinished").is_err());
}

#[test]
fn completion_without_server_range_replaces_only_identifier_prefix() {
    let applied = prepare_completion_application("#hea", 4, &completion_item("heading")).unwrap();
    assert_eq!(
        applied,
        CompletionApplication {
            source: "#heading".to_owned(),
            cursor: 8,
            fields: vec![],
        }
    );
}

#[test]
fn completion_transaction_preserves_unicode_crlf_and_one_undo() {
    use crate::completion_edit::{CompletionCoordinates, CompletionTransaction};
    use tiptoptyp_core::document::WindowSessionId;
    let before = "😀\r\n#al";
    let mut document = tiptoptyp::mitex_document::Document::new(
        WindowSessionId::new(1),
        before,
        DocumentKind::Typst,
    );
    let mut item = completion_item("alpha");
    item.text_edit = Some(LspTextEdit {
        range: LspRange {
            start: LspPosition::new(1, 1),
            end: LspPosition::new(1, 3),
        },
        new_text: "alpha".into(),
    });
    item.additional_text_edits.push(LspTextEdit {
        range: LspRange {
            start: LspPosition::new(0, 0),
            end: LspPosition::new(0, 0),
        },
        new_text: "é".into(),
    });
    let transaction = CompletionTransaction::prepare(
        document.key(),
        before,
        6,
        &item,
        CompletionCoordinates::Canonical,
    )
    .unwrap();
    assert_eq!(transaction.commit(&mut document, 6).unwrap(), 10..10);
    assert_eq!(document.source(), "é😀\r\n#alpha");
    document.history_step(false, 10).unwrap();
    assert_eq!(document.source(), before);
    assert!(document.history_step(false, 6).is_none());
    for range in [
        LspRange {
            start: LspPosition::new(0, 1),
            end: LspPosition::new(0, 2),
        },
        LspRange {
            start: LspPosition::new(1, 3),
            end: LspPosition::new(1, 1),
        },
        LspRange {
            start: LspPosition::new(99, 0),
            end: LspPosition::new(99, 0),
        },
    ] {
        item.text_edit.as_mut().unwrap().range = range;
        assert!(
            CompletionTransaction::prepare(
                document.key(),
                before,
                6,
                &item,
                CompletionCoordinates::Display
            )
            .is_err()
        );
        assert_eq!(document.source(), before);
    }
}

#[test]
fn completion_transaction_rejects_changed_revision_epoch_and_owner() {
    use crate::completion_edit::{CompletionCoordinates, CompletionTransaction};
    use tiptoptyp_core::document::WindowSessionId;
    for change in 0..3 {
        let mut document = tiptoptyp::mitex_document::Document::new(
            WindowSessionId::new(1),
            "al",
            DocumentKind::Typst,
        );
        let transaction = CompletionTransaction::prepare(
            document.key(),
            "al",
            2,
            &completion_item("alpha"),
            CompletionCoordinates::Display,
        )
        .unwrap();
        match change {
            0 => document.edit(2, |source| source.push('x')),
            1 => document.replace_unprojected_untitled("replacement"),
            _ => {
                document = tiptoptyp::mitex_document::Document::new(
                    WindowSessionId::new(2),
                    "al",
                    DocumentKind::Typst,
                )
            }
        }
        let before = document.source().clone();
        let key = document.key();
        assert!(transaction.commit(&mut document, 2).is_err());
        assert_eq!(document.source(), &before);
        assert_eq!(document.key(), key);
    }
}

#[test]
fn completion_applies_snippet_and_additional_edits_atomically() {
    let mut item = completion_item("ignored fallback");
    item.label = "bar".to_owned();
    item.insert_text_is_snippet = true;
    item.text_edit = Some(LspTextEdit {
        range: LspRange {
            start: LspPosition::new(1, 0),
            end: LspPosition::new(1, 2),
        },
        new_text: "bar(${1:x})$0".to_owned(),
    });
    item.additional_text_edits.push(LspTextEdit {
        range: LspRange {
            start: LspPosition::new(0, 0),
            end: LspPosition::new(0, 0),
        },
        new_text: "#let helper = 1\n".to_owned(),
    });

    let applied = prepare_completion_application("foo\nba", 6, &item).unwrap();
    assert_eq!(applied.source, "#let helper = 1\nfoo\nbar(x)");
    assert_eq!(
        applied.cursor,
        applied
            .source
            .chars()
            .position(|character| character == 'x')
            .unwrap()
    );
}

#[test]
fn completion_rejects_invalid_and_overlapping_server_edits() {
    let mut item = completion_item("replacement");
    item.text_edit = Some(LspTextEdit {
        range: LspRange {
            start: LspPosition::new(0, 1),
            end: LspPosition::new(0, 3),
        },
        new_text: "ok".to_owned(),
    });
    item.additional_text_edits.push(LspTextEdit {
        range: LspRange {
            start: LspPosition::new(0, 2),
            end: LspPosition::new(0, 2),
        },
        new_text: "overlap".to_owned(),
    });
    assert!(
        prepare_completion_application("abcd", 3, &item)
            .unwrap_err()
            .contains("overlap")
    );

    item.additional_text_edits.clear();
    item.text_edit.as_mut().unwrap().range.start.character =
        tiptoptyp_core::text::Utf16Column::new(99);
    item.text_edit.as_mut().unwrap().range.end.character =
        tiptoptyp_core::text::Utf16Column::new(100);
    assert!(prepare_completion_application("abcd", 3, &item).is_err());
    assert!(prepare_completion_application("abcd", 99, &completion_item("x")).is_err());
}

#[test]
fn first_frame_hover_state_installs_without_reentering_the_context_lock() {
    let context = egui::Context::default();
    let delay = Duration::from_millis(275);

    context
        .run_ui(egui::RawInput::default(), |ui| {
            // This is the same first-frame operation that once prevented
            // the native window from ever painting. epaint detects a
            // nested context lock as a deadlock, so completing this call
            // is the regression assertion.
            install_hover_runtime_config(ui.ctx(), delay);
            clear_asset_hover_candidate(ui.ctx());
            clear_native_hover_overlay(ui.ctx());
            assert!(current_asset_hover_candidate(ui.ctx()).is_none());
        })
        .drop_without_applying_deltas();

    let id = hover_runtime_config_id(&context);
    let installed = context
        .data(|data| data.get_temp::<HoverRuntimeConfig>(id))
        .expect("the first frame should publish hover timing state");
    assert_eq!(installed.delay, delay);
}

#[test]
fn designated_typst_entry_remains_visible_while_editing_other_file_kinds() {
    for document_kind in [
        DocumentKind::Typst,
        DocumentKind::Text,
        DocumentKind::Pdf,
        DocumentKind::Image,
    ] {
        assert!(source_preview_available_for(document_kind, true));
        assert!(preview_visible_for(document_kind, ViewMode::Split, true));
    }

    assert!(!source_preview_available_for(DocumentKind::Text, false));
    assert!(!preview_visible_for(
        DocumentKind::Text,
        ViewMode::Split,
        false
    ));
    assert!(!preview_visible_for(
        DocumentKind::Text,
        ViewMode::Code,
        true
    ));
    assert!(preview_visible_for(
        DocumentKind::Pdf,
        ViewMode::Code,
        false
    ));
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[test]
fn local_webview_failure_is_explicit_and_never_switches_renderers() {
    for paused in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        app.lifecycle.request_resume();
        app.lifecycle.activate();
        app.preview = PreviewController::new(false, PreviewPreference::Interactive);
        let generation = crate::tinymist::Generation(1);
        app.preview.connection.start(generation);
        app.preview.connection.initialized(generation);
        app.preview.connection.connect(
            generation,
            url::Url::parse("http://127.0.0.1:23625").unwrap(),
        );
        app.compilation_paused = paused;
        app.fail_local_webview("child webview could not load".into());
        assert!(!app.pdfium_preview_requested());
        assert!(app.compile_deadline.is_none());
        assert_eq!(
            app.preview_status_snapshot().failure_reason(),
            Some("Failed: child webview could not load".into())
        );
        app.compile_deadline = None;
        app.fail_local_webview("repeated error".into());
        assert!(
            app.compile_deadline.is_none(),
            "same failure cannot enqueue another build"
        );
    }
}

#[test]
fn egui_color_conversion_preserves_unmultiplied_alpha_channels() {
    // Use channels that survive Color32's quantized premultiplied storage exactly.
    let color = Color32::from_rgba_unmultiplied(255, 34, 68, 128);
    assert_eq!(rgba_from_color(color), Rgba::from_rgba(255, 34, 68, 128));
    assert_eq!(color_from_rgba(rgba_from_color(color)), color);
}

#[test]
fn pausing_blocks_automatic_builds_but_not_explicit_pdf_or_capture_work() {
    assert!(compilation_run_allowed(false, false, false));
    assert!(!compilation_run_allowed(true, false, false));
    assert!(compilation_run_allowed(true, true, false));
    assert!(compilation_run_allowed(true, false, true));
    assert_eq!(tinymist_preview_refresh(false), PreviewRefresh::OnType);
    assert_eq!(tinymist_preview_refresh(true), PreviewRefresh::OnSave);
    assert!(tinymist_language_features_ready(
        DocumentKind::Typst,
        true,
        true
    ));
    assert!(!tinymist_language_features_ready(
        DocumentKind::Typst,
        false,
        true
    ));
    assert!(!tinymist_language_features_ready(
        DocumentKind::Typst,
        true,
        false
    ));
    assert!(!tinymist_language_features_ready(
        DocumentKind::Text,
        true,
        true
    ));
    assert_eq!(
        compilation_toggle_copy(false),
        ("Pause", "Pause preview updates")
    );
    assert_eq!(
        compilation_toggle_copy(true),
        ("Resume", "Resume preview updates")
    );
    assert_eq!(
        compilation_notice(true),
        ("Automatic preview updates paused", NoticeKind::Info)
    );
    assert_eq!(
        compilation_notice(false),
        ("Automatic preview updates resumed", NoticeKind::Success)
    );
}

#[test]
fn pause_shortcut_does_not_fall_through_to_the_less_specific_build_shortcut() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    context.set_os(egui::os::OperatingSystem::Mac);
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    app.snapshot_scene = None;
    app.document_mut().replace_loaded_unprojected(
        "A document".into(),
        directory.path().join("paper.typ"),
        DocumentKind::Typst,
        None,
    );
    app.settings.preview_preference = PreviewPreference::Pdfium;
    app.preview.set_requested_backend(PreviewPreference::Pdfium);
    let modifiers = Modifiers {
        command: true,
        mac_cmd: true,
        shift: true,
        ..Modifiers::NONE
    };
    for expected in [true, false] {
        context
            .run_ui(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key: egui::Key::R,
                        physical_key: Some(egui::Key::R),
                        pressed: true,
                        repeat: false,
                        modifiers,
                    }],
                    ..Default::default()
                },
                |ui| app.handle_shortcuts(ui.ctx(), None),
            )
            .drop_without_applying_deltas();
        assert_eq!(
            app.compilation_paused, expected,
            "Cmd+Shift+R must toggle preview updates"
        );
        assert!(
            app.document_workflow.pending_export.is_none(),
            "pause must not start a PDF export"
        );
    }
}

#[test]
fn toolbar_build_buttons_follow_the_preview_backend() {
    use crate::language_support::BuildEngineKind;
    let tex = crate::tex::settings::BuildEngine::XeLatex;
    assert_eq!(
        compile_button_label(Some(BuildEngineKind::Typst), true, tex),
        "Tinymist"
    );
    assert_eq!(
        compile_button_label(Some(BuildEngineKind::Typst), false, tex),
        "Typst"
    );
    assert_eq!(
        compile_button_label(Some(BuildEngineKind::Tex), true, tex),
        "XeLaTeX"
    );
    assert_eq!(compile_button_label(None, false, tex), "Compile");
    // Pause belongs to compiler-fed previews only, never Tinymist.
    assert!(compilation_pause_button_visible(
        Some(BuildEngineKind::Typst),
        false
    ));
    assert!(!compilation_pause_button_visible(
        Some(BuildEngineKind::Typst),
        true
    ));
    assert!(compilation_pause_button_visible(
        Some(BuildEngineKind::Tex),
        false
    ));
    assert!(!compilation_pause_button_visible(None, false));
    // Manual builds stay available even while automatic updates are paused.
    // TeX still respects the explicit build-enabled setting.
    for (source, interactive, kind, tex_enabled, expected) in [
        (true, true, DocumentKind::Typst, true, true),
        (false, true, DocumentKind::Typst, true, false),
        (true, false, DocumentKind::Typst, true, true),
        (true, false, DocumentKind::Tex, false, false),
        (true, false, DocumentKind::Tex, true, true),
    ] {
        assert_eq!(
            compile_button_enabled(source, interactive, kind, tex_enabled),
            expected
        );
    }
}

#[test]
fn compile_writes_beside_the_effective_saved_typst_entry() {
    assert_eq!(
        default_compile_pdf_path(
            None,
            DocumentKind::Typst,
            Some(Path::new("/project/chapters/main.typ")),
        ),
        Some(PathBuf::from("/project/chapters/main.pdf"))
    );
    assert_eq!(
        default_compile_pdf_path(
            Some(Path::new("/project/book.typ")),
            DocumentKind::Text,
            Some(Path::new("/project/metadata.toml")),
        ),
        Some(PathBuf::from("/project/book.pdf"))
    );
    assert_eq!(
        default_compile_pdf_path(None, DocumentKind::Typst, None),
        None,
        "an unsaved document must ask the user for an output path"
    );
    assert_eq!(
        default_compile_pdf_path(
            None,
            DocumentKind::Text,
            Some(Path::new("/project/notes.txt")),
        ),
        None
    );
}

#[test]
fn compiling_snapshot_hides_pages_without_destroying_shared_raster_state() {
    assert!(snapshot_scene_hides_preview_pages(Some(
        UiSnapshotScene::PreviewCompiling
    )));
    assert!(!snapshot_scene_hides_preview_pages(Some(
        UiSnapshotScene::ProblemsPanel
    )));
    assert!(!snapshot_scene_hides_preview_pages(None));
}

#[test]
fn raster_gated_snapshot_scenes_do_not_clobber_an_in_flight_build() {
    for scene in [
        UiSnapshotScene::Main,
        UiSnapshotScene::ProblemsPanel,
        UiSnapshotScene::FindReplace,
    ] {
        assert_eq!(settled_snapshot_preview_status(scene, false), None);
    }
    assert_eq!(
        settled_snapshot_preview_status(UiSnapshotScene::Main, true),
        Some(PreviewStatus::Ready(Duration::ZERO))
    );
    assert_eq!(
        settled_snapshot_preview_status(UiSnapshotScene::ProblemsPanel, true),
        Some(PreviewStatus::Error)
    );
}

#[test]
fn pinned_restart_retains_exactly_one_existing_interactive_surface() {
    assert!(retain_preview_surface_for_restart(true, true, true, true));
    assert!(!retain_preview_surface_for_restart(false, true, true, true));
    assert!(!retain_preview_surface_for_restart(true, false, true, true));
    assert!(!retain_preview_surface_for_restart(true, true, false, true));
    assert!(!retain_preview_surface_for_restart(true, true, true, false));
}

#[test]
fn replacement_preview_server_forces_navigation_even_when_its_url_is_reused() {
    let url = "http://127.0.0.1:4173/preview";
    assert!(!webview_navigation_required(Some(url), url, false));
    assert!(webview_navigation_required(Some(url), url, true));
    assert!(webview_navigation_required(
        Some(url),
        "http://127.0.0.1:4174/preview",
        false
    ));
}

#[test]
fn command_clicking_a_link_takes_priority_over_source_preview_sync() {
    assert!(!source_preview_jump_gesture(
        SourcePreviewTrigger::ModifierClick,
        true,
        false,
        true,
        true,
    ));
    assert!(source_preview_jump_gesture(
        SourcePreviewTrigger::ModifierClick,
        true,
        false,
        true,
        false,
    ));
    assert!(source_preview_jump_gesture(
        SourcePreviewTrigger::DoubleClick,
        false,
        true,
        false,
        false,
    ));
}

#[test]
fn cursor_coordinates_are_one_based_and_unicode_scalar_aware() {
    let source = "a🦀b\nsecond";
    assert_eq!(line_column_at_char(source, 0), (1, 1));
    assert_eq!(line_column_at_char(source, 2), (1, 3));
    assert_eq!(line_column_at_char(source, 4), (2, 1));
    assert_eq!(line_column_at_char(source, usize::MAX), (2, 7));
}

#[test]
fn semantic_hover_tracks_identifiers_and_nearby_call_parentheses() {
    let source = "#text(fill: blue)[hello]";
    let mut data = hover_test_data(source);
    assert_eq!(data.hover_token_range(2), Some(1..5));
    assert_eq!(data.hover_token_range(5), Some(1..5));
    assert_eq!(data.hover_token_range(8), Some(6..10));
    assert_eq!(data.hover_token_range(0), None);
    assert_eq!(hover_test_data("").hover_token_range(0), None);
}

#[test]
fn semantic_hover_reply_identity_rejects_dismissed_or_replaced_targets() {
    let mut hover = EditorHoverState {
        key: DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(4), 2, 9),
        range: 3..8,
        request_token: 17,
        uri: "file:///workspace/main.typ".to_owned(),
        version: 9,
        phase: HoverPhase::Pending,
    };
    assert!(hover.accepts_response(&hover.uri, hover.version, hover.request_token));
    assert!(!hover.accepts_response(&hover.uri, hover.version, 18));
    assert!(!hover.accepts_response("file:///workspace/other.typ", hover.version, 17));
    assert!(!hover.accepts_response(&hover.uri, 10, 17));
    let uri = hover.uri.clone();
    hover.complete_response(&uri, 9, 18, Some(Arc::from("wrong request")));
    assert!(hover.accepts_response(&uri, 9, 17));
    hover.complete_response(&uri, 9, 17, None);
    assert!(!hover.accepts_response(&uri, 9, 17));
    hover.complete_response(&uri, 9, 17, Some(Arc::from("late duplicate")));
    assert!(hover.detail().is_none());
    for phase in [HoverPhase::Unrequested, HoverPhase::Unavailable] {
        hover.phase = phase;
        assert!(!hover.accepts_response(&uri, 9, 17));
    }
}

fn hover_test_data(source: &str) -> crate::editor_data::EditorDerivedData {
    let mut data = crate::editor_data::EditorDerivedData::default();
    data.prepare_source(&crate::document::DocumentSnapshot::fixture(
        DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(1), 1, 1),
        source,
    ));
    data
}

#[test]
fn semantic_hover_respects_math_operator_boundaries_not_symbol_names() {
    for (source, target) in [
        ("$ v^L in C^oo([epsilon,t_*];H_sigma^k) $", "sigma"),
        ("$ v^L in C^oo([epsilon,t_*];epsilon^k) $", "epsilon"),
        ("$ A_beta + delta-theta + x_gamma.alt $", "beta"),
        ("$ A_beta + delta-theta + x_gamma.alt $", "theta"),
        ("$ A_beta + delta-theta + x_gamma.alt $", "gamma"),
        ("$ A_beta + delta-theta + x_gamma.alt $", "alt"),
        ("$ A_gamma + sigma-epsilon $", "epsilon"),
        ("$ A_gamma + sigma-epsilon $", "sigma"),
        ("$ alpha^beta_(gamma/delta) $", "alpha"),
        ("$ alpha^beta_(gamma/delta) $", "beta"),
        ("$ alpha^beta_(gamma/delta) $", "gamma"),
        ("$ alpha^beta_(gamma/delta) $", "delta"),
        ("🦀 café $ H_sigma^k $", "sigma"),
        ("#let code_name-long = 1", "code_name-long"),
        ("#sym.arrow.r", "arrow"),
        ("#sym.alpha.r", "r"),
    ] {
        let byte = source.find(target).unwrap();
        let start = source[..byte].chars().count();
        let mut data = hover_test_data(source);
        // Include the insertion position after the final glyph, where egui
        // places a pointer on that glyph's right half, whatever follows it.
        for cursor in start..=start + target.chars().count() {
            assert_eq!(
                data.hover_token_range(cursor),
                Some(start..start + target.chars().count()),
                "source={source:?} cursor={cursor}"
            );
        }
    }
}

#[test]
#[ignore = "requires a real Tinymist executable; set TIPTOPTYP_TEST_TINYMIST to override discovery"]
fn real_tinymist_hover_targets_respect_math_syntax_boundaries() {
    fn wait_for(
        sidecar: &TinymistSidecar,
        accept: impl Fn(&TinymistEvent) -> bool,
    ) -> TinymistEvent {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            while let Some(event) = sidecar.try_recv() {
                assert!(
                    !matches!(&event, TinymistEvent::Error { fatal: true, .. }),
                    "Tinymist failed: {event:?}"
                );
                if accept(&event) {
                    return event;
                }
            }
            assert!(
                Instant::now() < deadline,
                "Timed out waiting for Tinymist hover probe"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let program = std::env::var_os("TIPTOPTYP_TEST_TINYMIST")
        .map(PathBuf::from)
        .unwrap_or_else(|| resolve_tool(ToolKind::Tinymist, &ToolPreference::default()).program);
    let project = tempfile::tempdir().unwrap();
    let source = "$ v^L in C^oo([epsilon,t_*];H_sigma^k) $\n$ v^L in C^oo([epsilon,t_*];epsilon^k) $\n$ A_beta + delta-theta $";
    let backing =
        UnsavedTextDocument::create(project.path(), project.path(), "Hover.typ", source).unwrap();
    let sidecar = TinymistSidecar::new(crate::worker::RepaintTarget::test());
    let mut config = TinymistConfig::new(project.path()).with_executable(program);
    config.start_preview = false;
    let generation = sidecar.start_workspace(config).unwrap();
    wait_for(&sidecar, |event| {
        matches!(event, TinymistEvent::Initialized { .. })
    });
    let document = backing.text_document(1, source);
    let uri = document.uri.clone();
    sidecar.did_open(generation, document, Vec::new()).unwrap();
    let mut data = hover_test_data(source);
    let mut token = 0;
    for name in ["epsilon", "sigma", "beta", "theta"] {
        for (byte, _) in source.match_indices(name) {
            token += 1;
            let start = source[..byte].chars().count();
            let range = data.hover_token_range(start + 1).unwrap();
            let position = lsp_position_at_scalar(source, ScalarOffset::new(range.start));
            sidecar
                .hover_document(generation, uri.clone(), 1, position, token)
                .unwrap();
            let event = wait_for(
                &sidecar,
                |event| matches!(event, TinymistEvent::Hovered { request_token, .. } if *request_token == token),
            );
            let TinymistEvent::Hovered { contents, .. } = event else {
                unreachable!()
            };
            assert!(
                contents.is_some_and(|text| !text.trim().is_empty()),
                "No hover at {name} byte {byte}"
            );
        }
    }
    sidecar.did_close(generation, uri).unwrap();
    sidecar.stop_workspace(generation).unwrap();
    wait_for(&sidecar, |event| {
        matches!(event, TinymistEvent::Stopped { .. })
    });
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[test]
fn web_navigation_keeps_preview_routes_embedded_but_rejects_other_origins() {
    let base = "http://127.0.0.1:4173/preview/index.html";
    assert!(same_web_origin(
        base,
        "http://127.0.0.1:4173/assets/page.svg"
    ));
    assert!(same_web_origin(base, "http://127.0.0.1:4173/#page=12"));
    assert!(!same_web_origin(base, "https://typst.app/docs"));
    assert!(!same_web_origin(base, "http://127.0.0.1:4174/preview"));
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[test]
fn reused_preview_webview_routes_against_the_current_server_origin() {
    let mut context = PreviewNavigationContext {
        base_url: "http://127.0.0.1:4173/preview".to_owned(),
        project_root: PathBuf::from("/tmp/project"),
        source_dir: Some(PathBuf::from("/tmp/project/chapters")),
    };
    let replacement = "http://127.0.0.1:4174/preview";
    assert_eq!(
        preview_navigation_action(&context, replacement),
        PreviewNavigationAction::Dispatch(replacement.to_owned())
    );

    context.base_url = replacement.to_owned();
    assert_eq!(
        preview_navigation_action(&context, replacement),
        PreviewNavigationAction::Embed
    );
    assert_eq!(
        preview_navigation_action(&context, "https://example.com/docs"),
        PreviewNavigationAction::Dispatch("https://example.com/docs".to_owned())
    );
    assert_eq!(
        preview_new_window_target(&context, "https://example.com/docs"),
        Some("https://example.com/docs".to_owned())
    );
}

#[test]
fn linked_pdf_pages_are_converted_from_one_based_urls() {
    assert_eq!(
        pdf_page_from_url(&url::Url::parse("file:///tmp/paper.pdf#page=7").unwrap()),
        Some(6)
    );
    assert_eq!(
        pdf_page_from_url(&url::Url::parse("file:///tmp/paper.pdf?page=3").unwrap()),
        Some(2)
    );
    assert_eq!(
        pdf_page_from_url(&url::Url::parse("file:///tmp/paper.pdf#section").unwrap()),
        None
    );
    assert_eq!(internal_pdf_page_target("#page=9"), Some(8));
}

#[test]
fn image_texture_rebuild_uses_raster_not_logical_dimensions() {
    let rgba = vec![255; 2 * 3 * 4];
    let image = preview_color_image([2, 3], &rgba);
    assert_eq!(image.size, [2, 3]);
    assert_eq!(image.pixels.len(), 6);
}

#[test]
fn queued_exports_follow_edits_but_never_cross_documents() {
    let mut pending = Some(PendingExport {
        automatic_destination: false,
        path: PathBuf::from("old-document.pdf"),
        source: PdfSource {
            tab: Some(0),
            epoch: 7,
        },
        intent: PdfWriteIntent::Export,
        after_artifact_generation: None,
    });
    assert_eq!(
        take_ready_export(
            &mut pending,
            PdfSource {
                tab: Some(0),
                epoch: 8
            },
            12,
            Some(ArtifactKey {
                revision: 12,
                generation: 41,
            }),
        ),
        None
    );
    assert!(pending.is_none());

    let expected = PendingExport {
        automatic_destination: false,
        path: PathBuf::from("current-document.pdf"),
        source: PdfSource {
            tab: Some(0),
            epoch: 8,
        },
        intent: PdfWriteIntent::Compile,
        after_artifact_generation: None,
    };
    let mut pending = Some(expected.clone());
    assert_eq!(
        take_ready_export(
            &mut pending,
            PdfSource {
                tab: Some(0),
                epoch: 8
            },
            13,
            Some(ArtifactKey {
                revision: 13,
                generation: 42,
            }),
        ),
        Some(expected)
    );
}

#[test]
fn queued_export_waits_for_a_strictly_newer_current_artifact() {
    let expected = PendingExport {
        automatic_destination: false,
        path: PathBuf::from("rebuilt-document.pdf"),
        source: PdfSource {
            tab: Some(0),
            epoch: 8,
        },
        intent: PdfWriteIntent::Export,
        after_artifact_generation: Some(41),
    };
    let mut pending = Some(expected.clone());

    assert_eq!(
        take_ready_export(
            &mut pending,
            PdfSource {
                tab: Some(0),
                epoch: 8
            },
            13,
            Some(ArtifactKey {
                revision: 13,
                generation: 41,
            }),
        ),
        None,
        "the cached same-revision artifact must not satisfy the export"
    );
    assert!(pending.is_some());
    assert_eq!(
        take_ready_export(
            &mut pending,
            PdfSource {
                tab: Some(0),
                epoch: 8
            },
            13,
            Some(ArtifactKey {
                revision: 12,
                generation: 42,
            }),
        ),
        None,
        "a newer artifact for a stale editor revision must not satisfy it"
    );
    assert!(pending.is_some());
    assert_eq!(
        take_ready_export(
            &mut pending,
            PdfSource {
                tab: Some(0),
                epoch: 8
            },
            13,
            Some(ArtifactKey {
                revision: 13,
                generation: 42,
            }),
        ),
        Some(expected)
    );
}

#[test]
fn pdf_output_reuses_only_a_stable_current_artifact() {
    let current = Some(ArtifactKey {
        revision: 13,
        generation: 41,
    });

    let stable =
        pdf_output_requires_new_artifact(true, false, false, PreviewStatus::Ready(Duration::ZERO));
    assert!(!stable);
    assert!(pdf_artifact_reusable_for_output(current, true, 13, stable));

    for requires_new in [
        pdf_output_requires_new_artifact(true, true, false, PreviewStatus::Ready(Duration::ZERO)),
        pdf_output_requires_new_artifact(true, false, true, PreviewStatus::Ready(Duration::ZERO)),
        pdf_output_requires_new_artifact(true, false, false, PreviewStatus::Waiting),
        pdf_output_requires_new_artifact(true, false, false, PreviewStatus::Compiling),
        pdf_output_requires_new_artifact(true, false, false, PreviewStatus::Error),
    ] {
        assert!(requires_new);
        assert!(!pdf_artifact_reusable_for_output(
            current,
            true,
            13,
            requires_new
        ));
    }

    assert!(!pdf_artifact_reusable_for_output(current, false, 13, false));
    assert!(!pdf_artifact_reusable_for_output(current, true, 14, false));
}

#[test]
fn typst_link_fragments_map_to_unicode_source_positions() {
    let url = url::Url::parse("file:///tmp/chapter.typ#line=2:2").unwrap();
    assert_eq!(source_position_from_url(&url), Some((2, 2)));
    assert_eq!(char_index_at_line_column("one\n🦀two\n", 2, 2), 5);
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[test]
fn preview_server_document_links_route_back_to_project_files() {
    let project = tempfile::tempdir().unwrap();
    let source_dir = project.path().join("chapters");
    let linked = project.path().join("assets/other paper.pdf");
    std::fs::create_dir_all(&source_dir).unwrap();
    std::fs::create_dir_all(linked.parent().unwrap()).unwrap();
    std::fs::write(&linked, b"%PDF-test").unwrap();

    let routed = preview_document_file_url(
        "http://127.0.0.1:4173/assets/other%20paper.pdf#page=4",
        project.path(),
        Some(&source_dir),
    )
    .unwrap();
    let routed = url::Url::parse(&routed).unwrap();
    assert_eq!(
        routed.to_file_path().unwrap(),
        linked.canonicalize().unwrap()
    );
    assert_eq!(routed.fragment(), Some("page=4"));
    assert!(
        preview_document_file_url(
            "http://127.0.0.1:4173/assets/viewer.js",
            project.path(),
            Some(&source_dir),
        )
        .is_none()
    );
}

#[test]
fn atomic_write_replaces_a_file_with_exact_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("document.pdf");
    atomic_write(&path, b"first").unwrap();
    atomic_write(&path, b"%PDF-exact\0bytes").unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"%PDF-exact\0bytes");
}

#[test]
fn autosave_requires_a_known_disk_fingerprint() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("document.typ");
    std::fs::write(&path, "= Original").unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.snapshot_scene = None;
    app.document_mut().replace_loaded_unprojected(
        "= Edited".into(),
        path.clone(),
        DocumentKind::Typst,
        None,
    );
    assert!(!app.save_to_with_intent(path.clone(), SaveIntent::Auto, &context));
    assert_eq!(fs::read_to_string(path).unwrap(), "= Original");
}

#[test]
fn project_root_uses_nearest_marker() {
    let directory = tempfile::tempdir().unwrap();
    let project = directory.path().join("project");
    let source = project.join("chapters");
    std::fs::create_dir_all(project.join(".git")).unwrap();
    std::fs::create_dir_all(&source).unwrap();
    assert_eq!(discover_project_root(&source), project);
}

#[test]
fn opening_a_file_only_invalidates_the_tree_when_the_workspace_changes() {
    let root = Path::new("/project");
    assert!(preserve_workspace_snapshot_for_open(
        Some(root),
        root,
        Path::new("/project/chapters/intro.typ")
    ));
    assert!(!preserve_workspace_snapshot_for_open(
        Some(root),
        root,
        Path::new("/another-project/main.typ")
    ));
    assert!(!preserve_workspace_snapshot_for_open(
        None,
        root,
        Path::new("/project/main.typ")
    ));
}

#[test]
fn first_workspace_switch_rejects_the_previous_roots_snapshot() {
    let previous_root = Path::new("/workspaces/mytypst");
    let selected_root = Path::new("/workspaces/log-illposed-ns");
    let remembered_document = selected_root.join("main-notation-aligned.typ");

    assert!(!preserve_workspace_snapshot_for_open(
        Some(previous_root),
        selected_root,
        &remembered_document,
    ));
}

#[test]
fn workspace_font_refresh_matches_catalog_directory_exclusions() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(directory.path().join("assets/fonts")).unwrap();
    std::fs::create_dir_all(directory.path().join("node_modules/package")).unwrap();
    std::fs::write(directory.path().join("assets/fonts/local.otf"), b"font").unwrap();
    std::fs::write(
        directory.path().join("node_modules/package/ignored.ttf"),
        b"font",
    )
    .unwrap();
    std::fs::write(directory.path().join("notes.txt"), b"not a font").unwrap();

    let snapshot = WorkspaceSnapshot::scan(directory.path()).unwrap();
    let files = workspace_snapshot_font_files(&snapshot);
    assert_eq!(files.len(), 1);
    assert!(files[0].ends_with("assets/fonts/local.otf"));
}

#[test]
fn compact_paths_keep_the_tail_and_unicode_character_budget() {
    let path = "/Users/example/Documents/文稿/chapters/introduction.typ";
    let compact = tail_elide(path, 18);
    assert!(compact.starts_with('…'));
    assert!(compact.ends_with("introduction.typ"));
    assert_eq!(compact.chars().count(), 18);
}

#[test]
fn workspace_copy_actions_produce_name_absolute_and_root_relative_text() {
    let root = Path::new("/project");
    let path = root.join("docs/guide.typ");

    assert_eq!(
        workspace_copy_text(&path, root, WorkspaceCopyKind::FileName).as_deref(),
        Some("guide.typ")
    );
    assert_eq!(
        workspace_copy_text(&path, root, WorkspaceCopyKind::FilePath).as_deref(),
        Some("/project/docs/guide.typ")
    );
    assert_eq!(
        workspace_copy_text(&path, root, WorkspaceCopyKind::RelativePath).as_deref(),
        Some("docs/guide.typ")
    );
    assert_eq!(
        workspace_copy_text(
            Path::new("/elsewhere/guide.typ"),
            root,
            WorkspaceCopyKind::RelativePath,
        ),
        None
    );
}

#[test]
fn file_context_menu_exposes_each_copy_contract() {
    use egui_kittest::{Harness, kittest::Queryable as _};

    let path = PathBuf::from("/project/docs/guide.typ");
    let expected_path = path.clone();
    let mut harness = Harness::builder()
        .with_size(Vec2::new(320.0, 360.0))
        .build_ui_state(
            move |ui, action| {
                show_workspace_popup_ui(ui, &path, true, false, true, action);
            },
            None::<AppPopupAction>,
        );
    harness.run();

    for label in ["Copy File Name", "Copy File Path", "Copy Relative Path"] {
        assert!(
            harness.query_by_label_contains(label).is_some(),
            "missing {label}"
        );
    }
    assert!(harness.query_by_label_contains(reveal_label()).is_some());
    harness.get_by_label_contains("Copy Relative Path").click();
    harness.run();

    match harness.state() {
        Some(AppPopupAction::Workspace(WorkspaceMenuAction::Copy {
            path,
            kind: WorkspaceCopyKind::RelativePath,
        })) => assert_eq!(path, &expected_path),
        other => panic!("unexpected context-menu action: {other:?}"),
    }
    assert_eq!(
        workspace_context_menu_size(true, &egui::Style::default()).y,
        workspace_context_menu_size(false, &egui::Style::default()).y
            + (METRICS.menu.row_height + theme::SPACE.small) * 2.0
    );
}

#[test]
fn recent_workspace_context_menu_exposes_removal_without_selecting_the_row() {
    use egui_kittest::{Harness, kittest::Queryable as _};

    let path = PathBuf::from("/project/recent");
    let mut harness = Harness::builder()
        .with_size(Vec2::new(360.0, 180.0))
        .build_ui_state(
            move |ui, action| {
                if let Some(next) = show_recent_workspace_row(ui, &path, 340.0) {
                    *action = Some(next);
                }
            },
            None::<RecentWorkspaceAction>,
        );
    harness.run();
    harness
        .get_by_label_contains("/project/recent")
        .click_secondary();
    harness.step();
    assert_eq!(harness.state(), &None);
    assert!(harness.query_by_label("Remove from Recents").is_some());
}

#[test]
fn title_bar_file_and_view_popups_expose_their_dynamic_actions() {
    use egui_kittest::{Harness, kittest::Queryable as _};

    let shortcuts = ShortcutBindings::current_defaults();
    let path = PathBuf::from("/project/main.typ");
    let file_shortcuts = shortcuts.clone();
    let mut file_harness = Harness::builder()
        .with_size(Vec2::new(320.0, 360.0))
        .build_ui_state(
            move |ui, action| {
                show_file_popup_ui(ui, true, true, Some(&path), false, &file_shortcuts, action);
            },
            None::<AppPopupAction>,
        );
    file_harness.run();
    file_harness.get_by_label_contains("Rename").click();
    file_harness.run();
    assert!(matches!(
        file_harness.state(),
        Some(AppPopupAction::Command(AppCommand::Rename))
    ));

    let view_size = command_popup_size(CommandMenu::View, &egui::Style::default());
    let mut view_harness = Harness::builder()
        .with_size(view_size + Vec2::splat(32.0))
        .build_ui_state(
            move |ui, action| {
                show_view_popup_ui(
                    ui,
                    CommandAvailability {
                        can_undo: true,
                        source_preview: true,
                        ..Default::default()
                    },
                    &shortcuts,
                    action,
                );
            },
            None::<AppPopupAction>,
        );
    view_harness.run();
    view_harness
        .get_by_label_contains("Compare Undo Versions")
        .click();
    view_harness.run();
    assert!(matches!(
        view_harness.state(),
        Some(AppPopupAction::Command(AppCommand::CompareUndoVersions))
    ));
    view_harness.get_by_label_contains("Packages").click();
    view_harness.run();
    assert!(matches!(
        view_harness.state(),
        Some(AppPopupAction::Command(AppCommand::Packages))
    ));
}

#[test]
fn popup_anchor_clamps_inside_even_tiny_viewports() {
    assert_eq!(
        clamp_popup_anchor(
            Pos2::new(900.0, 700.0),
            Vec2::new(280.0, 320.0),
            Vec2::new(220.0, 160.0),
        ),
        Pos2::new(4.0, 4.0)
    );
    assert_eq!(
        clamp_popup_anchor(
            Pos2::new(900.0, 700.0),
            Vec2::new(200.0, 100.0),
            Vec2::new(640.0, 480.0),
        ),
        Pos2::new(436.0, 376.0)
    );
}

#[test]
fn status_log_popup_hugs_its_bottom_anchor_and_only_grows_for_visible_rows() {
    let size = status_log_popup_size(4);
    assert_eq!(size.x, METRICS.menu.status_log_size.x);
    assert!(size.y < METRICS.menu.status_log_size.y);
    assert_eq!(status_log_popup_size(100).y, METRICS.menu.status_log_size.y);

    let anchor = clamp_popup_above_anchor(Pos2::new(500.0, 700.0), size, Vec2::new(1_000.0, 800.0));
    assert_eq!(anchor.y + size.y, 700.0);
}

#[test]
fn popup_blur_requires_sustained_focus_loss_and_refocus_cancels_it() {
    let now = Instant::now();
    let mut focus = PopupFocus::default();
    assert!(!focus.observe(Some(false), now,));
    assert!(!focus.observe(Some(true), now,));
    assert_eq!(focus, PopupFocus::Focused);
    assert!(!focus.observe(Some(false), now,));
    assert!(!focus.observe(Some(true), now + POPUP_BLUR_GRACE / 2,));
    assert_eq!(focus.blur_started(), None);
    assert!(!focus.observe(Some(false), now + POPUP_BLUR_GRACE,));
    assert!(focus.observe(Some(false), now + POPUP_BLUR_GRACE * 2,));
}

#[test]
fn process_close_keeps_its_original_owner_when_the_last_tab_is_retired() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
    let initial = app.document_key();
    assert!(app.begin_process_close());
    app.tabs = app.tabs.empty_after();
    assert!(app.process_close_pending());
    assert_eq!(app.document_key(), initial);
    assert!(!app.begin_process_close());
    app.finish_process_close(false);
    assert!(!app.process_close_pending());
    assert_eq!(app.document_key(), app.document().key());
    let current = app.document().key();
    app.document_workflow.allow_close_for(current);
    app.finish_process_close(false);
    assert!(
        app.close_accepted(),
        "an unowned completion cannot revoke another close permit"
    );
}

#[test]
fn each_popup_open_gets_independent_scroll_memory() {
    assert_ne!(app_popup_scroll_id(1), app_popup_scroll_id(2));
}

#[test]
fn fallback_menu_rows_keep_their_caption_left_aligned() {
    let context = egui::Context::default();
    let row = egui::Rect::from_min_size(egui::Pos2::new(10.0, 10.0), egui::Vec2::new(200.0, 32.0));
    let mut output = context.run_ui(egui::RawInput::default(), |ui| {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(row));
        menu_row(&mut child, "Save", "⌘S");
    });
    output.textures_delta.clear();
    let mut caption = None;
    let mut shortcut = None;
    for shape in &output.shapes {
        if let egui::Shape::Text(text) = &shape.shape {
            if text.galley.text() == "Save" {
                caption = Some(text.pos);
            } else if text.galley.text() == "⌘S" {
                shortcut = Some(text.pos);
            }
        }
    }
    let caption = caption.expect("caption text");
    let shortcut = shortcut.expect("shortcut text");
    assert!(
        caption.x < row.center().x,
        "caption stays left: {caption:?} in {row:?}"
    );
    assert!(
        shortcut.x > row.center().x,
        "shortcut stays right: {shortcut:?} in {row:?}"
    );
}

#[test]
fn menu_availability_distinguishes_the_document_from_a_pinned_source_preview() {
    let text_with_pinned_preview = CommandAvailability {
        empty_workspace: false,
        can_undo: false,
        can_redo: false,
        can_redo_alternate: false,
        saved_document: false,
        typesetting_document: false,
        source_preview: true,
        interactive_preview: false,
        ..Default::default()
    };
    assert!(text_with_pinned_preview.allows(command_spec(AppCommand::ExportPdf).requirement));
    assert!(!text_with_pinned_preview.allows(command_spec(AppCommand::Format).requirement));
}

#[test]
fn settings_font_dropdown_opens_and_selects_a_catalog_family() {
    use egui_kittest::{Harness, kittest::Queryable as _};

    let catalog = FontCatalog::snapshot_fixture();
    let mut harness = Harness::builder()
        .with_size(Vec2::new(520.0, 460.0))
        .build_ui_state(
            move |ui, selection| {
                if let Some(next) = show_font_family_picker(
                    ui,
                    "tested-font-picker",
                    &catalog,
                    None,
                    None,
                    "System UI",
                    true,
                ) {
                    *selection = Some(next);
                }
            },
            None::<FontPickerSelection>,
        );
    harness.run();
    harness.get_by_value("System UI").click();
    harness.run();
    assert!(harness.query_by_label("Project Sans").is_some());
    harness.get_by_label("Project Sans").click();
    harness.run();
    assert!(matches!(
        harness.state(),
        Some(FontPickerSelection::Family { name, .. }) if name == "Project Sans"
    ));
}

#[test]
fn tooltip_markdown_link_dispatches_its_normalized_target() {
    use egui_kittest::{Harness, kittest::Queryable as _};

    let (sender, receiver) = mpsc::channel();
    let mut harness = Harness::builder()
        .with_size(Vec2::new(420.0, 160.0))
        .build_ui(move |ui| {
            show_markdown(ui, "Read [the guide](www\\.example.com/guide)", &sender);
        });
    harness.run();
    assert!(harness.query_by_label("www.example.com/guide").is_none());
    harness.get_by_label("the guide").click();
    harness.run();
    assert_eq!(
        receiver.try_recv(),
        Ok("https://www.example.com/guide".to_owned())
    );
}

#[test]
fn tooltip_code_jobs_are_cached_while_a_popup_scrolls() {
    let context = egui::Context::default();
    let highlighter = GenericSyntaxHighlighter::default();
    let mut typst_highlighter = SyntaxHighlighter::default();
    let palette = theme::default_syntax_palette(true);
    for _ in 0..2 {
        let _ = cached_tooltip_code_job(
            &context,
            &highlighter,
            &mut typst_highlighter,
            "let value = 1",
            "typc",
            true,
            palette,
        );
    }

    let cache_id = viewport_scoped_id(&context, "tooltip-code-cache");
    let cache = context.data(|data| data.get_temp::<TooltipCodeCache>(cache_id));
    assert_eq!(cache.as_ref().map(|cache| cache.jobs.len()), Some(1));

    for index in 0..33 {
        let source = format!("let value = {index}");
        let _ = cached_tooltip_code_job(
            &context,
            &highlighter,
            &mut typst_highlighter,
            &source,
            "typ",
            true,
            palette,
        );
    }
    let cache = context
        .data(|data| data.get_temp::<TooltipCodeCache>(cache_id))
        .unwrap();
    assert_eq!(cache.jobs.len(), 32);
    assert!(
        cache
            .jobs
            .iter()
            .all(|entry| entry.source != "let value = 0")
    );
    assert!(
        cache
            .jobs
            .iter()
            .any(|entry| entry.source == "let value = 32")
    );
}

/// Window size for an editor menu with the given rows, measured from real
/// fonts so tests assert the same stretch-to-fit sizing as production.
fn sized_editor_menu(
    ui: &egui::Ui,
    has_link: bool,
    has_table: bool,
    math: Option<&crate::math_conversion::Target>,
    can_format: bool,
) -> Vec2 {
    let bindings = ShortcutBindings::current_defaults();
    let rows = editor_menu_row_specs(
        has_link,
        has_table,
        math,
        can_format,
        &[],
        &bindings,
        &|chord| ui.ctx().format_shortcut(&chord),
    );
    let separators = editor_menu_separators(has_link, has_table, can_format);
    let has_flyout = math.is_some_and(|target| target.single_alternative().is_none());
    let choices = math
        .filter(|_| has_flyout)
        .map(|target| target.choices())
        .unwrap_or(&[]);
    let geometry = editor_menu_geometry(ui.ctx(), ui.style(), &rows, choices, separators);
    editor_context_menu_size(ui.style(), &geometry, has_flyout)
}

#[test]
fn editor_context_menu_exposes_the_link_under_the_pointer() {
    use egui_kittest::{Harness, kittest::Queryable as _};

    let mut harness = Harness::builder()
        .with_size(Vec2::new(320.0, 360.0))
        .build_ui_state(
            |ui, action| {
                show_editor_context_menu_ui(
                    ui,
                    EditorContextMenuOptions {
                        diagnostic_fix: None,
                        can_undo: false,
                        can_redo: false,
                        has_selection: false,
                        can_format: true,
                        can_sync_preview: true,
                        link: Some("https://example.com/docs"),
                        table: None,
                        math: None,
                        liquid_selection: None,
                        refactor: None,
                    },
                    &ShortcutBindings::current_defaults(),
                    action,
                );
            },
            None::<EditorMenuAction>,
        );
    harness.run();
    harness
        .get_by_label_contains("Open Link in Browser")
        .click();
    harness.run();
    assert_eq!(
        harness.state(),
        &Some(EditorMenuAction::OpenLink(
            "https://example.com/docs".to_owned()
        ))
    );
    let context = egui::Context::default();
    crate::theme::configure_test_fonts(&context);
    let with_link = std::cell::Cell::new(Vec2::ZERO);
    let without_link = std::cell::Cell::new(Vec2::ZERO);
    context
        .run_ui(egui::RawInput::default(), |ui| {
            with_link.set(sized_editor_menu(ui, true, false, None, true));
            without_link.set(sized_editor_menu(ui, false, false, None, true));
        })
        .textures_delta
        .clear();
    assert!(
        with_link.get().y > without_link.get().y,
        "a link row grows the menu: {:?} vs {:?}",
        with_link.get(),
        without_link.get()
    );
}

#[test]
fn menu_columns_fit_their_longest_labels_with_room_for_larger_fonts() {
    let context = egui::Context::default();
    crate::theme::configure_test_fonts(&context);
    context
        .run_ui(egui::RawInput::default(), |ui| {
            // Every rendered row must fit inside the measured parent column, and
            // every choice inside the measured flyout column, with room to spare
            // for larger interface fonts.
            let bindings = ShortcutBindings::current_defaults();
            let tex = crate::math_conversion::Target::at("\\[x\\]", 2, DocumentKind::Tex)
                .expect("display TeX math");
            let rows =
                editor_menu_row_specs(true, true, Some(&tex), true, &[], &bindings, &|chord| {
                    ui.ctx().format_shortcut(&chord)
                });
            let geometry =
                editor_menu_geometry(ui.ctx(), ui.style(), &rows, &["Inline math \\(...\\)"], 4);
            let widths = super::popup_layout::editor_menu_widths(
                ui.ctx(),
                ui.style(),
                &rows,
                &["Inline math \\(...\\)"],
            );
            for row in &rows {
                let need = super::popup_layout::menu_row_content_width(
                    ui.ctx(),
                    ui.style(),
                    row.label,
                    &row.right,
                );
                assert!(
                    need <= widths.parent,
                    "row {:?} needs {need} but the column fits {}",
                    row.label,
                    widths.parent
                );
            }
            let widest = rows
                .iter()
                .map(|row| {
                    super::popup_layout::menu_row_content_width(
                        ui.ctx(),
                        ui.style(),
                        row.label,
                        &row.right,
                    )
                })
                .fold(0.0, f32::max);
            assert!(
                widths.parent - widest < 48.0,
                "the parent column stretches to fit, not to a fixed width: {} vs {widest}",
                widths.parent
            );
            let choice_need = super::popup_layout::menu_row_content_width(
                ui.ctx(),
                ui.style(),
                "Inline math \\(...\\)",
                "",
            );
            assert!(
                choice_need <= geometry.submenu_content,
                "choice needs {choice_need} but the flyout fits {}",
                geometry.submenu_content
            );
        })
        .textures_delta
        .clear();
}

#[test]
fn tex_math_menu_examples_use_monospace_without_changing_the_caption_font() {
    let style = egui::Style::default();
    for label in [r"Inline math \(...\)", r"Display math \[...\]"] {
        let job = super::popup_layout::menu_caption_job(&style, label, Color32::WHITE);
        assert_eq!(job.text, label);
        assert_eq!(job.sections.len(), 2);
        assert_eq!(
            job.sections[0].format.font_id,
            egui::TextStyle::Button.resolve(&style)
        );
        assert_eq!(
            job.sections[1].format.font_id.family,
            egui::FontFamily::Monospace
        );
        let code = &job.sections[1].byte_range;
        assert!(job.text[code.start.0..code.end.0].starts_with('\\'));
    }
    let ordinary = super::popup_layout::menu_caption_job(&style, "Undo", Color32::WHITE);
    assert_eq!(ordinary.sections.len(), 1);
}

#[test]
fn tex_math_flyout_offers_the_opposite_form_and_dispatches_its_exact_choice() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    for (source, choice, absent) in [
        (r"\(x\),", r"Display math \[...\]", "Inline math"),
        (r"\[x\]", r"Inline math \(...\)", "Display math"),
    ] {
        let target = crate::math_conversion::Target::at(source, 2, DocumentKind::Tex).unwrap();
        let expected = EditorMenuAction::ConvertMath(target.clone(), choice.into());
        let mut harness = Harness::builder()
            .with_size(egui::vec2(640.0, 650.0))
            .build_ui_state(
                move |ui, action| {
                    show_editor_context_menu_ui(
                        ui,
                        EditorContextMenuOptions {
                            can_undo: true,
                            can_redo: true,
                            has_selection: false,
                            can_format: true,
                            can_sync_preview: false,
                            link: None,
                            table: None,
                            math: Some(&target),
                            liquid_selection: None,
                            refactor: None,
                            diagnostic_fix: None,
                        },
                        &ShortcutBindings::current_defaults(),
                        action,
                    )
                },
                None::<EditorMenuAction>,
            );
        harness.run();
        harness.get_by_label("Convert to… ›").hover();
        harness.run();
        assert!(harness.query_by_label_contains(absent).is_none());
        harness.get_by_label_contains(choice).click();
        harness.run();
        assert_eq!(harness.state(), &Some(expected));
    }
}

#[test]
fn editor_context_menu_reserves_a_tex_flyout_column_without_per_choice_height() {
    let context = egui::Context::default();
    crate::theme::configure_test_fonts(&context);
    let plain = std::cell::Cell::new(Vec2::ZERO);
    let single = std::cell::Cell::new(Vec2::ZERO);
    let flyout = std::cell::Cell::new(Vec2::ZERO);
    let typst = crate::math_conversion::Target::at("$x$", 1, DocumentKind::Typst)
        .expect("inline Typst math");
    let tex = crate::math_conversion::Target::at("\\[ x \\]", 2, DocumentKind::Tex)
        .expect("display TeX math");
    assert_eq!(tex.choices().len(), 7);
    context
        .run_ui(egui::RawInput::default(), |ui| {
            plain.set(sized_editor_menu(ui, false, false, None, true));
            single.set(sized_editor_menu(ui, false, false, Some(&typst), true));
            flyout.set(sized_editor_menu(ui, false, false, Some(&tex), true));
        })
        .textures_delta
        .clear();
    let (plain, single, flyout) = (plain.get(), single.get(), flyout.get());
    assert_eq!(
        single.y - plain.y,
        METRICS.menu.row_height + theme::SPACE.small,
        "the direct convert row takes one line: {plain:?} vs {single:?}"
    );
    assert!(
        flyout.x > plain.x,
        "a TeX menu reserves a flyout column: {plain:?} vs {flyout:?}"
    );
    assert_eq!(
        flyout.y, single.y,
        "seven choices must not grow the window past one direct row: {single:?} vs {flyout:?}"
    );
}

#[test]
fn typst_math_menu_offers_the_other_form_directly_without_a_flyout() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let source = "$α + x$";
    let target = crate::math_conversion::Target::at(source, 3, DocumentKind::Typst).unwrap();
    let expected = target.clone();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(640.0, 480.0))
        .build_ui_state(
            move |ui, action| {
                show_editor_context_menu_ui(
                    ui,
                    EditorContextMenuOptions {
                        diagnostic_fix: None,
                        can_undo: true,
                        can_redo: true,
                        has_selection: true,
                        can_format: true,
                        can_sync_preview: true,
                        link: None,
                        table: None,
                        math: Some(&target),
                        liquid_selection: None,
                        refactor: None,
                    },
                    &ShortcutBindings::current_defaults(),
                    action,
                );
            },
            None::<EditorMenuAction>,
        );
    harness.run();
    // No parent row and no flyout: the single alternative stands alone.
    assert!(harness.query_by_label("Convert to… ›").is_none());
    harness
        .get_by_label_contains("Convert to display math")
        .click();
    harness.run();
    assert_eq!(
        harness.state(),
        &Some(EditorMenuAction::ConvertMath(
            expected,
            "Display math".to_owned()
        ))
    );
}

#[test]
fn convert_submenu_hides_until_hovered_and_places_choices_beside_the_parent() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let source = "\\[ α + x \\]";
    let target = crate::math_conversion::Target::at(source, 4, DocumentKind::Tex).unwrap();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(640.0, 480.0))
        .build_ui_state(
            move |ui, action| {
                show_editor_context_menu_ui(
                    ui,
                    EditorContextMenuOptions {
                        diagnostic_fix: None,
                        can_undo: true,
                        can_redo: true,
                        has_selection: true,
                        can_format: true,
                        can_sync_preview: true,
                        link: None,
                        table: None,
                        math: Some(&target),
                        liquid_selection: None,
                        refactor: None,
                    },
                    &ShortcutBindings::current_defaults(),
                    action,
                );
            },
            None::<EditorMenuAction>,
        );
    harness.run();
    assert!(harness.query_by_label_contains("Inline math \\(").is_none());
    harness.get_by_label("Convert to… ›").hover();
    harness.run();
    let parent = harness.get_by_label("Convert to… ›").rect();
    let choice = harness.get_by_label_contains("Inline math \\(").rect();
    assert!(
        parent.width() < 400.0,
        "parent rows narrow for the measured column instead of stretching: {parent:?}"
    );
    assert!(
        choice.left() >= parent.right() - 4.0,
        "choices open beside the parent row: {parent:?} {choice:?}"
    );
    assert!(
        choice.left() - parent.right() < 40.0,
        "the flyout card attaches without a giant empty gap: {parent:?} {choice:?}"
    );
    assert!(
        (choice.top() - parent.top()).abs() < METRICS.menu.row_height * 2.0,
        "the flyout anchors at the parent row: {parent:?} {choice:?}"
    );
    // Leaving both rows closes the flyout without selecting anything.
    harness.get_by_label_contains("Undo").hover();
    harness.run();
    assert!(harness.query_by_label_contains("Inline math \\(").is_none());
    assert!(harness.state().is_none());
}

#[test]
fn reopened_conversion_menu_does_not_inherit_the_previous_flyout() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let target = crate::math_conversion::Target::at("\\[x\\]", 2, DocumentKind::Tex).unwrap();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(640.0, 650.0))
        .build_ui_state(
            move |ui, generation| {
                ui.push_id(*generation, |ui| {
                    show_editor_context_menu_ui(
                        ui,
                        EditorContextMenuOptions {
                            diagnostic_fix: None,
                            can_undo: true,
                            can_redo: true,
                            has_selection: true,
                            can_format: true,
                            can_sync_preview: true,
                            link: None,
                            table: None,
                            math: Some(&target),
                            liquid_selection: None,
                            refactor: None,
                        },
                        &ShortcutBindings::current_defaults(),
                        &mut None,
                    );
                });
            },
            0_u64,
        );
    harness.run();
    harness.get_by_label("Convert to… ›").hover();
    harness.run();
    assert!(harness.query_by_label_contains("equation*").is_some());
    // A new popup generation opens away from the conversion row. Its first
    // painted frame must not flash the previous popup's flyout.
    *harness.state_mut() = 1;
    harness.hover_at(Pos2::new(600.0, 620.0));
    harness.run_steps(1);
    assert!(harness.query_by_label_contains("equation*").is_none());
}

#[test]
fn rendered_menu_geometry_matches_sized_geometry_exactly() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    // Config: Convert + 8 command rows + Format, with separators after Redo
    // and before Format. Rendered rows must stack to exactly the sized height
    // (taller clips the last row, shorter leaves empty space) and fill
    // exactly the measured column widths.
    let source = "\\[ α + x \\]";
    let target = crate::math_conversion::Target::at(source, 4, DocumentKind::Tex).unwrap();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(640.0, 480.0))
        .build_ui_state(
            move |ui, action| {
                let bindings = ShortcutBindings::current_defaults();
                let rows = editor_menu_row_specs(
                    false,
                    false,
                    Some(&target),
                    true,
                    &[],
                    &bindings,
                    &|chord| ui.ctx().format_shortcut(&chord),
                );
                let separators = editor_menu_separators(false, false, true);
                let geometry =
                    editor_menu_geometry(ui.ctx(), ui.style(), &rows, target.choices(), separators);
                let widths = super::popup_layout::editor_menu_widths(
                    ui.ctx(),
                    ui.style(),
                    &rows,
                    target.choices(),
                );
                ui.data_mut(|data| {
                    data.insert_temp(
                        egui::Id::new("menu-geometry-probe"),
                        (
                            widths.parent,
                            geometry.rows_height,
                            geometry.submenu_content,
                        ),
                    );
                });
                show_editor_context_menu_ui(
                    ui,
                    EditorContextMenuOptions {
                        diagnostic_fix: None,
                        can_undo: true,
                        can_redo: true,
                        has_selection: true,
                        can_format: true,
                        can_sync_preview: true,
                        link: None,
                        table: None,
                        math: Some(&target),
                        liquid_selection: None,
                        refactor: None,
                    },
                    &bindings,
                    action,
                );
            },
            None::<EditorMenuAction>,
        );
    harness.run();
    let (parent_content, rows_height, submenu_content): (f32, f32, f32) = harness
        .ctx
        .data(|data| data.get_temp(egui::Id::new("menu-geometry-probe")).unwrap());
    let first = harness.get_by_label("Convert to… ›").rect();
    let last = harness.get_by_label_contains("Format Document").rect();
    assert!(
        (last.bottom() - first.top() - rows_height).abs() < 1.0,
        "rows stack to exactly the sized height: {} vs {rows_height}",
        last.bottom() - first.top()
    );
    assert!(
        (first.width() - parent_content).abs() < 1.0,
        "parent rows fill exactly the measured column: {} vs {parent_content}",
        first.width()
    );
    harness.get_by_label("Convert to… ›").hover();
    harness.run();
    let choice = harness.get_by_label_contains("equation*").rect();
    assert!(
        (choice.width() - submenu_content).abs() < 1.0,
        "flyout rows fill exactly the measured column: {} vs {submenu_content}",
        choice.width()
    );
}

#[test]
fn menu_item_rows_highlight_their_background_on_hover() {
    let context = egui::Context::default();
    let mut output = context.run_ui(egui::RawInput::default(), |ui| {
        menu_item(ui, "Copy", None);
    });
    output.textures_delta.clear();
    let idle_fills: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) => Some(rect.fill),
            _ => None,
        })
        .collect();
    let row = egui::Rect::from_min_size(egui::Pos2::new(10.0, 10.0), egui::Vec2::new(200.0, 32.0));
    // Buttons paint with the previous frame's widget state, so hover needs
    // two passes to appear.
    let mut output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0))),
            events: vec![egui::Event::PointerMoved(Pos2::new(100.0, 26.0))],
            ..Default::default()
        },
        |ui| {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(row));
            menu_item(&mut child, "Copy", None);
        },
    );
    output.textures_delta.clear();
    let mut output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0))),
            events: vec![egui::Event::PointerMoved(Pos2::new(100.0, 26.0))],
            ..Default::default()
        },
        |ui| {
            ui.ctx().data_mut(|data| {
                data.insert_temp(
                    egui::Id::new("menu-highlight-fill"),
                    (
                        ui.visuals().faint_bg_color,
                        ui.visuals().widgets.hovered.bg_stroke.color,
                    ),
                )
            });
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(row));
            menu_item(&mut child, "Copy", None);
        },
    );
    output.textures_delta.clear();
    let (highlight, accent): (egui::Color32, egui::Color32) = context
        .data(|data| data.get_temp(egui::Id::new("menu-highlight-fill")))
        .unwrap();
    assert_ne!(
        highlight,
        egui::Color32::TRANSPARENT,
        "the theme must offer a visible hover fill"
    );
    // The hover fill must differ from the menu card surface itself: the old
    // code painted `hovered.weak_bg_fill`, which the theme sets to the same
    // elevated surface as the card, making hover invisible.
    assert!(
        output.shapes.iter().any(|shape| match &shape.shape {
            egui::Shape::Rect(rect) =>
                rect.fill == highlight && rect.rect.contains(Pos2::new(100.0, 26.0)),
            _ => false,
        }),
        "hovering a menu row paints its highlight fill"
    );
    assert!(
        output.shapes.iter().any(|shape| match &shape.shape {
            egui::Shape::Rect(rect) =>
                rect.stroke.color == accent && rect.rect.contains(Pos2::new(100.0, 26.0)),
            _ => false,
        }),
        "hovering a menu row paints its accent border"
    );
    assert!(idle_fills.iter().all(|fill| *fill != highlight));
}

#[test]
fn editor_context_menu_offers_the_static_table_under_the_pointer() {
    use egui_kittest::{Harness, kittest::Queryable as _};

    let source = "#table(columns: 2, [Name], [Value])";
    let cursor = source[..source.find("Name").unwrap()].chars().count();
    let table = BoundTableTarget {
        key: DocumentKey {
            owner: tiptoptyp_core::document::WindowSessionId::new(1),
            epoch: 0,
            revision: 0,
        },
        target: Box::new(TableTarget::Typst(
            editable_table_at(source, cursor).expect("static table"),
        )),
    };
    let expected = table.clone();
    let mut harness = Harness::builder()
        .with_size(Vec2::new(320.0, 400.0))
        .build_ui_state(
            move |ui, action| {
                show_editor_context_menu_ui(
                    ui,
                    EditorContextMenuOptions {
                        diagnostic_fix: None,
                        can_undo: false,
                        can_redo: false,
                        has_selection: false,
                        can_format: true,
                        can_sync_preview: true,
                        link: None,
                        table: Some(&table),
                        math: None,
                        liquid_selection: None,
                        refactor: None,
                    },
                    &ShortcutBindings::current_defaults(),
                    action,
                );
            },
            None::<EditorMenuAction>,
        );
    harness.run();
    harness.get_by_label_contains("Edit Table…").click();
    harness.run();

    assert_eq!(
        harness.state(),
        &Some(EditorMenuAction::EditTable(expected))
    );
    let context = egui::Context::default();
    crate::theme::configure_test_fonts(&context);
    let with_table = std::cell::Cell::new(Vec2::ZERO);
    let without_table = std::cell::Cell::new(Vec2::ZERO);
    context
        .run_ui(egui::RawInput::default(), |ui| {
            with_table.set(sized_editor_menu(ui, false, true, None, true));
            without_table.set(sized_editor_menu(ui, false, false, None, true));
        })
        .textures_delta
        .clear();
    assert!(
        with_table.get().y > without_table.get().y,
        "a table row grows the menu: {:?} vs {:?}",
        with_table.get(),
        without_table.get()
    );
}

#[test]
fn secondary_press_selection_keeps_only_presses_inside_the_range() {
    let range = CCursorRange::two(CCursor::new(4), CCursor::new(9));
    assert_eq!(
        editor_view::secondary_press_selection(Some(range), Some(6)),
        Some(range)
    );
    assert_eq!(
        editor_view::secondary_press_selection(Some(range), Some(4)),
        Some(range)
    );
    assert_eq!(
        editor_view::secondary_press_selection(Some(range), Some(9)),
        Some(range)
    );
    assert_eq!(
        editor_view::secondary_press_selection(Some(range), Some(3)),
        None
    );
    assert_eq!(
        editor_view::secondary_press_selection(Some(range), Some(10)),
        None
    );
    assert_eq!(
        editor_view::secondary_press_selection(Some(range), None),
        None
    );
    assert_eq!(editor_view::secondary_press_selection(None, Some(6)), None);
    // Reversed ranges compare by sorted order but restore verbatim.
    let reversed = CCursorRange::two(CCursor::new(9), CCursor::new(4));
    assert_eq!(
        editor_view::secondary_press_selection(Some(reversed), Some(6)),
        Some(reversed)
    );
    assert_eq!(
        editor_view::secondary_press_selection(Some(reversed), Some(10)),
        None
    );
}

#[test]
fn right_click_inside_selection_preserves_it_for_copy() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    crate::theme::configure_test_fonts(&context);
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    app.snapshot_scene = None;
    // Overflow the viewport so points below the first line land on text.
    let body = (0..60)
        .map(|_| "aaa bbb ccc")
        .collect::<Vec<_>>()
        .join("\n");
    let char_count = body.chars().count();
    app.document_mut().replace_unprojected_untitled(&body);
    let frame = |app: &mut EditorApp, events: Vec<egui::Event>| {
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 480.0))),
                    events,
                    ..Default::default()
                },
                |ui| app.show_editor(ui),
            )
            .drop_without_applying_deltas();
    };
    let select = |app: &mut EditorApp, start: usize, end: usize| {
        app.store_editor_cursor(
            &context,
            CCursorRange::two(CCursor::new(start), CCursor::new(end)),
        );
    };
    let selection =
        |app: &mut EditorApp| app.editor_snapshot(&context).cursor.as_sorted_char_range();
    let secondary_click = |app: &mut EditorApp, pos: Pos2| {
        frame(
            app,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
        frame(
            app,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            }],
        );
    };
    frame(&mut app, Vec::new());
    // Selections only survive on the focused editor: egui collapses the
    // range when the widget does not own IME events.
    let editor_id = source_editor_id(&context);
    context.memory_mut(|memory| {
        memory.request_focus(editor_id);
    });
    // Whole-document selection: the press lands inside it and Copy keeps it.
    // Any editor point qualifies; the center is deterministically on text.
    select(&mut app, 0, char_count);
    frame(&mut app, Vec::new());
    secondary_click(&mut app, Pos2::new(320.0, 240.0));
    assert_eq!(
        {
            let range = selection(&mut app);
            (range.start.0, range.end.0)
        },
        (0, char_count),
        "right-click inside the selection must not deselect it"
    );
    // A press outside a small selection still moves the caret there: a point
    // on a far line clamps to a line end past the selected prefix.
    select(&mut app, 0, 3);
    frame(&mut app, Vec::new());
    secondary_click(&mut app, Pos2::new(320.0, 400.0));
    let collapsed = selection(&mut app);
    assert_eq!(collapsed.start, collapsed.end);
    assert!(
        collapsed.start.0 > 3,
        "an outside press moves the caret there: {collapsed:?}"
    );
}

#[test]
fn editor_context_popup_limits_typst_actions_to_typst_documents() {
    for (source, clicked, font) in [
        ("% #set text(font: \"Fira Sans\")\n", "Fira", true),
        (
            "\\begin{verbatim}\n#link(\"https://example.com/docs\")[Documentation]\n\\end{verbatim}\n",
            "example",
            false,
        ),
    ] {
        let at = source[..source.find(clicked).unwrap()].chars().count();
        let mut data = prepared_editor_data(source);
        let popup = editor_view::editor_context_popup(
            &mut data,
            source,
            DocumentKind::Typst,
            Pos2::ZERO,
            Some(at),
            DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(1), 0, 0),
        );
        if font {
            assert!(matches!(popup, AppPopup::FontSelector { .. }));
        } else {
            let AppPopup::Editor { link, .. } = popup else {
                panic!("expected the Typst link context menu")
            };
            assert_eq!(link.as_deref(), Some("https://example.com/docs"));
        }
        for kind in [DocumentKind::Tex, DocumentKind::Text] {
            let popup = editor_view::editor_context_popup(
                &mut data,
                source,
                kind,
                Pos2::ZERO,
                Some(at),
                DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(1), 0, 0),
            );
            let AppPopup::Editor {
                link, table, math, ..
            } = popup
            else {
                panic!("Typst font actions leaked into {kind:?}: {source:?}")
            };
            assert!(link.is_none(), "Typst link actions leaked into {kind:?}");
            assert!(table.is_none());
            assert!(math.is_none());
        }
    }
}

#[test]
fn source_and_docked_tex_context_menus_ignore_typst_literals() {
    use crate::git::editor::document_diff::DocumentDiff;
    for docked in [false, true] {
        for (source, clicked) in [
            ("% #set text(font: \"Fira Sans\")\n", "Fira"),
            (
                "\\begin{verbatim}\n#link(\"https://example.com/docs\")[Documentation]\n\\end{verbatim}\n",
                "example",
            ),
        ] {
            let directory = tempfile::tempdir().unwrap();
            let context = egui::Context::default();
            crate::theme::configure_test_fonts(&context);
            let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
            app.snapshot_scene = None;
            app.document_mut().replace_loaded_unprojected(
                source.into(),
                directory.path().join("context.tex"),
                DocumentKind::Tex,
                None,
            );
            if docked {
                app.document_diff = Some(DocumentDiff::new(source.into(), source));
            }
            let frame = |app: &mut EditorApp, events| {
                context
                    .run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                Pos2::ZERO,
                                Vec2::new(1200.0, 480.0),
                            )),
                            events,
                            ..Default::default()
                        },
                        |ui| app.show_editor(ui),
                    )
                    .drop_without_applying_deltas();
            };
            frame(&mut app, vec![]);
            let at = source[..source.find(clicked).unwrap()].chars().count();
            app.store_editor_cursor(&context, CCursorRange::one(CCursor::new(at)));
            let editor = source_editor_id(&context);
            context.memory_mut(|memory| memory.request_focus(editor));
            frame(&mut app, vec![]);
            let point = app.last_editor_caret.unwrap().rect.center();
            for pressed in [true, false] {
                frame(
                    &mut app,
                    vec![
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton {
                            pos: point,
                            button: egui::PointerButton::Secondary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            let Some(AppPopup::Editor {
                link, table, math, ..
            }) = &app.app_popup
            else {
                panic!("TeX right-click exposed Typst font actions (docked={docked})")
            };
            assert!(
                link.is_none(),
                "TeX right-click exposed Typst links (docked={docked})"
            );
            assert!(table.is_none());
            assert!(math.is_none());
            assert_eq!(app.document_diff.is_some(), docked);
            assert_eq!(app.document().source(), source);
        }
    }
}

#[test]
fn docked_diff_right_click_preserves_selection_and_math_conversion_target() {
    use crate::git::editor::document_diff::DocumentDiff;
    for (kind, source, formula, converted_source) in [
        (
            DocumentKind::Typst,
            "Body α $x$.\n",
            "$x$",
            "Body α $\nx\n$.\n",
        ),
        (
            DocumentKind::Tex,
            "Body α \\(x\\).\n",
            "\\(x\\).",
            "Body α \\[x.\\]\n",
        ),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        crate::theme::configure_test_fonts(&context);
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        app.snapshot_scene = None;
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            directory.path().join(if kind.is_typst() {
                "menu.typ"
            } else {
                "menu.tex"
            }),
            kind,
            None,
        );
        app.document_diff = Some(DocumentDiff::new(source.into(), source));
        let frame = |app: &mut EditorApp, events| {
            context
                .run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 480.0))),
                        events,
                        ..Default::default()
                    },
                    |ui| app.show_editor(ui),
                )
                .drop_without_applying_deltas();
        };
        frame(&mut app, vec![]);
        let x = source[..source.find('x').unwrap()].chars().count();
        let selected = CCursorRange::two(CCursor::new(x), CCursor::new(x + 1));
        app.store_editor_cursor(&context, selected);
        let editor = source_editor_id(&context);
        context.memory_mut(|memory| memory.request_focus(editor));
        frame(&mut app, vec![]);
        let point = app.last_editor_caret.unwrap().rect.center();
        for pressed in [true, false] {
            frame(
                &mut app,
                vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Secondary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert_eq!(
            app.editor_snapshot(&context).cursor,
            selected,
            "docked diff right-click discarded the selection for {kind:?}"
        );
        let Some(AppPopup::Editor {
            math: Some(target), ..
        }) = &app.app_popup
        else {
            panic!("docked diff right-click did not offer conversion for {kind:?}")
        };
        assert_eq!(target.original, formula);
        assert_eq!(
            target.single_alternative(),
            kind.is_typst()
                .then_some(("Convert to display math", "Display math"))
        );
        let choice = target
            .single_alternative()
            .map_or(target.choices()[0], |(_, choice)| choice);
        let mut converted = source.to_owned();
        converted.replace_range(target.range.clone(), &target.replacement(choice).unwrap());
        assert_eq!(converted, converted_source);
        assert!(
            app.document_diff.is_some(),
            "opening a menu closed the diff"
        );
        assert_eq!(app.document().source(), source);
        app.execute_app_command(AppCommand::Copy, &context, None);
        let mut copied = false;
        context
            .run_ui(egui::RawInput::default(), |_| {})
            .platform_output
            .commands
            .iter()
            .for_each(|command| {
                if let egui::OutputCommand::CopyText(text) = command {
                    copied |= text == "x";
                }
            });
        assert!(copied, "Copy lost the docked editor selection for {kind:?}");
    }
}

#[test]
fn table_editor_controls_keep_rows_and_columns_rectangular() {
    use egui_kittest::{
        Harness,
        kittest::{Queryable as _, by},
    };

    let source = "#table(columns: 2, [A], [B])";
    let cursor = source[..source.find("[A]").unwrap()].chars().count();
    let table = editable_table_at(source, cursor).unwrap();
    let original_call = char_range_slice(source, table.source_range.clone())
        .unwrap()
        .to_owned();
    let dialog = TypstTableEditorDialog {
        table,
        original_call,
        insertion_prefix: None,
        document_key: DocumentKey {
            owner: tiptoptyp_core::document::WindowSessionId::new(1),
            epoch: 3,
            revision: 7,
        },
        focus_first_cell: false,
        ui: Default::default(),
        error: None,
    };
    let mut fonts_ready = false;
    let mut harness = Harness::builder()
        .with_size(Vec2::new(760.0, 520.0))
        .build_ui_state(
            move |ui, state| {
                if !fonts_ready {
                    theme::configure_test_fonts(ui.ctx());
                    fonts_ready = true;
                    return;
                }
                if let Some(action) =
                    show_table_editor_ui(ui, &mut state.0, 700.0, 330.0, &AppSettings::default())
                {
                    state.1 = Some(action);
                }
            },
            (dialog, None::<TableEditorUiAction>),
        );
    harness.run();
    harness
        .get(
            by().role(egui::accesskit::Role::MultilineTextInput)
                .value("A"),
        )
        .focus();
    harness.run();
    harness
        .get(
            by().role(egui::accesskit::Role::MultilineTextInput)
                .value("A"),
        )
        .type_text("Edited ");
    harness.run();
    assert!(harness.state().0.table.cells[0][0].contains("Edited"));
    harness.get_by_label("Add row").click();
    harness.run();
    harness.get_by_label("Add column").click();
    harness.run();

    assert_eq!(harness.state().0.table.row_count(), 2);
    assert_eq!(harness.state().0.table.columns, 3);
    assert!(
        harness
            .state()
            .0
            .table
            .cells
            .iter()
            .all(|row| row.len() == 3)
    );
    harness.get_by_label("Apply").click();
    harness.run();
    assert_eq!(harness.state().1, Some(TableEditorUiAction::Apply));
}

#[test]
fn prepared_table_edit_is_one_unicode_safe_replacement_and_rejects_stale_source() {
    let source = "Préface\n#table(columns: 2, [Nom], [Valeur])\nFin";
    let cursor = source[..source.find("Nom").unwrap()].chars().count();
    let mut table = editable_table_at(source, cursor).unwrap();
    let original_call = char_range_slice(source, table.source_range.clone())
        .unwrap()
        .to_owned();
    table.cells[0][1] = "Édité".to_owned();
    let key = DocumentKey {
        owner: tiptoptyp_core::document::WindowSessionId::new(1),
        epoch: 4,
        revision: 9,
    };
    let dialog = TypstTableEditorDialog {
        table,
        original_call,
        insertion_prefix: None,
        document_key: key,
        focus_first_cell: false,
        ui: Default::default(),
        error: None,
    };

    let edit = prepare_table_source_edit(source, key, &dialog).unwrap();
    let mut applied = source.to_owned();
    applied.replace_range(edit.byte_range.clone(), &edit.replacement);
    assert!(applied.contains("[Édité]"));
    assert_eq!(
        edit.cursor,
        source[..edit.byte_range.start].chars().count() + edit.replacement.chars().count()
    );

    let stale = prepare_table_source_edit(
        source,
        DocumentKey {
            owner: tiptoptyp_core::document::WindowSessionId::new(1),
            epoch: 4,
            revision: 10,
        },
        &dialog,
    )
    .unwrap_err();
    assert!(stale.contains("document changed"));

    let changed_source = source.replacen("[Nom]", "[Other]", 1);
    let stale = prepare_table_source_edit(&changed_source, key, &dialog).unwrap_err();
    assert!(stale.contains("table source changed"));
}

#[test]
fn prepared_table_edit_refuses_dynamic_cell_source() {
    let source = "#table([Safe])";
    let mut table = editable_table_at(source, 2).unwrap();
    let original_call = char_range_slice(source, table.source_range.clone())
        .unwrap()
        .to_owned();
    table.cells[0][0] = "#let value = 1".to_owned();
    let key = DocumentKey {
        owner: tiptoptyp_core::document::WindowSessionId::new(1),
        epoch: 0,
        revision: 0,
    };
    let dialog = TypstTableEditorDialog {
        table,
        original_call,
        insertion_prefix: None,
        document_key: key,
        focus_first_cell: false,
        ui: Default::default(),
        error: None,
    };

    let error = prepare_table_source_edit(source, key, &dialog).unwrap_err();
    assert!(error.contains("not static Typst markup"));
}

#[test]
fn typst_override_grid_centers_headers_labels_samples_and_actions() {
    use egui_kittest::{Harness, kittest::Queryable as _};

    let mut fonts_configured = false;
    let mut harness = Harness::builder()
        .with_size(Vec2::new(1_600.0, 900.0))
        .build_ui(move |ui| {
            if !fonts_configured {
                let _ = theme::configure_editor_fonts(
                    ui.ctx(),
                    theme::FontRequest::default(),
                    theme::FontRequest::default(),
                    false,
                    theme::FONT_WEIGHT_NORMAL,
                    theme::FONT_WEIGHT_NORMAL,
                    None,
                );
                fonts_configured = true;
                return;
            }
            show_typst_override_editor(
                ui,
                &mut TypstStyleOverrides::default(),
                theme::default_syntax_palette(false),
                &syntect::highlighting::Theme::default(),
                &theme::FontWeightSupport::Discrete {
                    values: theme::EDITOR_FONT_WEIGHTS.to_vec(),
                    default: theme::FONT_WEIGHT_NORMAL,
                },
            );
        });
    harness.run();

    let syntax = harness
        .get_all_by_label("Syntax")
        .next()
        .unwrap()
        .rect()
        .center()
        .y;
    let sample_header = harness
        .get_all_by_label("Live sample")
        .next()
        .unwrap()
        .rect()
        .center()
        .y;
    assert!((syntax - sample_header).abs() <= 0.5);

    let role = harness.get_by_label("Plain text").rect().center().y;
    let sample = harness.get_by_label("Document text").rect().center().y;
    let reset = harness
        .get_all_by_label("Reset")
        .next()
        .unwrap()
        .rect()
        .center()
        .y;
    assert!((role - sample).abs() <= 0.5);
    assert!((role - reset).abs() <= 0.5);
}

#[test]
fn status_log_keeps_the_newest_one_hundred_entries() {
    let mut entries = VecDeque::new();
    for index in 0..105 {
        push_status_log_entry(
            &mut entries,
            StatusLogEntry {
                input: None,
                timestamp: format!("{index}Z"),
                detail: format!("entry {index}"),
                kind: NoticeKind::Info,
                overlay_since: None,
            },
        );
    }
    assert_eq!(entries.len(), STATUS_LOG_LIMIT);
    assert_eq!(entries.front().unwrap().detail, "entry 104");
    assert_eq!(entries.back().unwrap().detail, "entry 5");
}

#[test]
fn continuous_font_weight_is_committed_only_after_pointer_release() {
    let mut committed = 400;
    let mut staged = None;
    update_staged_font_weight(&mut committed, &mut staged, 535, true, true, false);
    assert_eq!(committed, 400);
    assert_eq!(staged, Some(535));

    update_staged_font_weight(&mut committed, &mut staged, 560, true, false, true);
    assert_eq!(committed, 560);
    assert_eq!(staged, None);

    update_staged_font_weight(&mut committed, &mut staged, 600, true, false, false);
    assert_eq!(committed, 600, "keyboard changes commit immediately");
}

#[test]
fn font_argument_selector_targets_only_set_text_string_values() {
    let source = "= 文稿\n#set text(font: \"Inter\", size: 11pt)\n#text(font: \"Wrong\")[body]";
    let font_byte = source.find("font").unwrap();
    let font_char = source[..font_byte].chars().count();
    let target = typst_font_argument_at(source, font_char).unwrap();
    assert_eq!(&source[target.value_range], "Inter");

    let wrong_byte = source.rfind("font").unwrap();
    let wrong_char = source[..wrong_byte].chars().count();
    assert_eq!(typst_font_argument_at(source, wrong_char), None);
    assert_eq!(typst_font_argument_at("#set par(justify: true)", 8), None);
}

#[test]
fn typst_web_links_are_detected_without_claiming_normal_editor_clicks() {
    let source = "= 文稿\n#link(\"www.example.com/docs?q=1\")[documentation]";
    for needle in ["link", "www.example.com", "documentation"] {
        let byte = source.find(needle).expect("fixture contains target");
        let character = source[..byte].chars().count();
        assert_eq!(
            typst_web_link_at(source, character),
            Some("https://www.example.com/docs?q=1".to_owned()),
            "pointer over {needle}"
        );
    }

    assert_eq!(typst_web_link_at(source, 0), None);
    let link_char = source[..source.find("link").unwrap()].chars().count();
    assert_eq!(
        typst_web_link_click_target(source, link_char, true, false),
        None,
        "an ordinary click must remain an editor action"
    );
    assert_eq!(
        typst_web_link_click_target(source, link_char, true, true),
        Some("https://www.example.com/docs?q=1".to_owned())
    );
    assert_eq!(typst_web_link_at("ordinary text", 0), None);
    assert_eq!(typst_web_link_at("#link(target)[dynamic]", 3), None);
    assert_eq!(typst_web_link_at("#link(\"file.typ\")[local]", 3), None);
    assert_eq!(
        typst_web_link_at("#other(\"https://example.com\")", 3),
        None
    );
}

#[test]
fn browser_link_targets_accept_http_and_www_but_reject_unsafe_schemes() {
    assert_eq!(
        normalize_browser_link_target("www.example.com/path"),
        Some("https://www.example.com/path".to_owned())
    );
    assert_eq!(
        normalize_browser_link_target("https://example.com/path#part"),
        Some("https://example.com/path#part".to_owned())
    );
    assert_eq!(normalize_browser_link_target("javascript:alert(1)"), None);
    assert_eq!(normalize_browser_link_target("notes.typ"), None);
}

#[test]
fn external_browser_links_report_a_success_notice() {
    assert_eq!(
        external_link_opened_notice("https://example.com"),
        Notice {
            message: "Opened https://example.com in the system browser".to_owned(),
            kind: NoticeKind::Success,
        }
    );
}

#[test]
fn refresh_arrow_geometry_stays_outside_the_arc() {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(14.0, 12.0));
    let geometry = refresh_icon_geometry(rect);
    let center = rect.center();
    let radius = geometry.arc[0].distance(center);

    assert_eq!(geometry.arc.last().copied(), Some(geometry.shaft[0]));
    assert_eq!(geometry.shaft[1], geometry.wing[0]);
    assert!(geometry.shaft[1].distance(center) > radius);

    let [a, b] = geometry.wing;
    let segment = b - a;
    let progress = ((center - a).dot(segment) / segment.length_sq()).clamp(0.0, 1.0);
    let closest = a + segment * progress;
    assert!(
        closest.distance(center) > radius,
        "the arrow wing must not cross back over the circular body"
    );
}

#[test]
fn preview_eye_uses_symmetric_curves_instead_of_straight_facets() {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(14.0));
    let geometry = eye_icon_geometry(rect);
    let center = rect.center();

    assert_eq!(geometry.upper[0], geometry.lower[0]);
    assert_eq!(geometry.upper[3], geometry.lower[3]);
    assert!(geometry.upper[1..3].iter().all(|point| point.y < center.y));
    assert!(geometry.lower[1..3].iter().all(|point| point.y > center.y));
    assert!(geometry.pupil_radius > METRICS.icon.stroke_width * 0.5);
}

#[test]
fn popup_cards_never_paint_dark_corner_shadows() {
    let context = egui::Context::default();
    theme::configure_styles(&context);
    let style = context.style_of(context.theme());
    let frame = theme::popup_card_frame(&style);
    assert_eq!(frame.shadow, egui::epaint::Shadow::NONE);
    assert_eq!(frame.corner_radius, egui::CornerRadius::same(8));
    assert_eq!(style.visuals.popup_shadow, egui::epaint::Shadow::NONE);
    assert_eq!(
        style.visuals.menu_corner_radius,
        egui::CornerRadius::same(8)
    );

    let viewport = theme::popup_viewport_builder("test popup");
    assert_eq!(viewport.transparent, Some(true));
    assert_eq!(viewport.decorations, Some(false));
    assert_eq!(viewport.has_shadow, Some(false));
    assert_eq!(viewport.taskbar, Some(false));
    assert_eq!(
        viewport.window_level,
        Some(egui::viewport::WindowLevel::AlwaysOnTop)
    );
}

#[test]
fn panel_headers_have_exact_and_gapless_geometry_for_varied_controls() {
    let context = egui::Context::default();
    theme::configure_styles(&context);
    let style = context.style_of(context.theme());
    let frame = theme::content_panel_frame(&style);
    assert_eq!(frame.inner_margin.left, 8);
    assert_eq!(frame.inner_margin.right, 8);
    assert_eq!(frame.inner_margin.top, 0);
    assert_eq!(frame.inner_margin.bottom, 0);

    let mut measurements = Vec::new();
    for (id, content) in [
        ("geometry-workspace-header", 0),
        ("geometry-compact-control-header", 1),
        ("geometry-preview-header", 2),
    ] {
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 180.0))),
                    ..Default::default()
                },
                |ui| {
                    let top = ui.available_rect_before_wrap().top();
                    let mut control_center = 0.0;
                    let header = theme::panel_header(ui, id, |ui| {
                        let response = match content {
                            0 => ui.add_sized([180.0, 20.0], egui::Label::new("…/project")),
                            1 => ui.label(RichText::new("chapter.typ").strong()),
                            _ => ui.selectable_label(true, "Interactive"),
                        };
                        control_center = response.rect.center().y;
                    });
                    measurements.push((
                        top,
                        header,
                        ui.available_rect_before_wrap().top(),
                        control_center,
                    ));
                },
            )
            .drop_without_applying_deltas();
    }

    for (top, header, body_top, control_center) in &measurements {
        assert!((header.top() - top).abs() < 0.01, "{measurements:?}");
        assert!(
            (header.height() - METRICS.chrome.panel_header_height).abs() < 0.01,
            "{measurements:?}"
        );
        assert!(
            (body_top - header.bottom()).abs() < 0.01,
            "{measurements:?}"
        );
        assert!(
            (control_center - header.center().y).abs() <= 0.51,
            "{measurements:?}"
        );
    }
    assert!(
        measurements.windows(2).all(|pair| {
            (pair[0].1.bottom() - pair[1].1.bottom()).abs() < 0.01
                && (pair[0].3 - pair[1].3).abs() < 0.01
        }),
        "{measurements:?}"
    );
}

#[test]
fn native_preview_bounds_stay_inside_the_panel_clip() {
    let available = Rect::from_min_max(Pos2::new(96.0, 30.0), Pos2::new(420.0, 260.0));
    let clip = Rect::from_min_max(Pos2::new(120.0, 48.0), Pos2::new(400.0, 220.0));

    assert_eq!(
        native_preview_content_rect(available, clip, false, false),
        Rect::from_min_max(Pos2::new(120.0, 48.0), Pos2::new(400.0, 220.0))
    );
}

#[test]
fn native_preview_leaves_clearance_for_border_grips() {
    let available = Rect::from_min_max(Pos2::new(96.0, 30.0), Pos2::new(420.0, 260.0));
    let content = native_preview_content_rect(available, available, true, true);
    assert_eq!(content.min, Pos2::new(100.0, 30.0));
    assert_eq!(content.max, Pos2::new(420.0, 256.0));
    assert!(available.contains_rect(content));
    let narrow = Rect::from_min_size(Pos2::ZERO, Vec2::splat(2.0));
    let content = native_preview_content_rect(narrow, narrow, true, true);
    assert!(content.width() >= 0.0 && content.height() >= 0.0);
}

#[test]
fn native_preview_bounds_follow_egui_zoom_without_moving_the_viewport_origin() {
    assert_eq!(
        scale_rect_from_egui_to_native(
            Rect::from_min_max(Pos2::new(100.0, 50.0), Pos2::new(300.0, 250.0)),
            Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 400.0)),
            1.15,
        )
        .map(|rect| [rect.left(), rect.top(), rect.right(), rect.bottom()]),
        Some([115.0, 57.5, 345.0, 287.5])
    );
}

#[test]
fn wide_explorer_header_and_body_cannot_grow_the_resized_panel() {
    let context = egui::Context::default();
    let mut widths = Vec::new();
    let mut header_geometry = Vec::new();
    for _ in 0..4 {
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
                    ..Default::default()
                },
                |ui| {
                    let response = egui::Panel::left("narrow-explorer-test")
                        .default_size(42.0)
                        .min_size(0.0)
                        .max_size(300.0)
                        .show(ui, |ui| {
                            let header =
                                theme::panel_header(ui, "narrow-explorer-header-test", |ui| {
                                    let _ = ui.add_sized(
                                        [500.0, 60.0],
                                        egui::Label::new("an overflowing explorer header"),
                                    );
                                });
                            header_geometry.push((header, ui.available_rect_before_wrap().top()));
                            let mut content =
                                clipped_panel_content_ui(ui, "narrow-explorer-content-test");
                            content.add_sized(
                                [500.0, 20.0],
                                egui::Label::new("a deliberately very wide tree row"),
                            );
                        });
                    widths.push(response.response.rect.width());
                },
            )
            .drop_without_applying_deltas();
    }
    assert!(widths.iter().all(|width| *width <= 43.0), "{widths:?}");
    assert!(
        header_geometry.iter().all(|(header, body_top)| {
            (header.height() - METRICS.chrome.panel_header_height).abs() < 0.01
                && (body_top - header.bottom()).abs() < 0.01
        }),
        "{header_geometry:?}"
    );
    assert!(
        header_geometry
            .iter()
            .zip(&widths)
            .all(|((header, _), panel_width)| header.width() <= *panel_width + 0.01),
        "headers={header_geometry:?}, panels={widths:?}"
    );
}

#[test]
fn explorer_reopen_restores_the_last_open_width() {
    let previous = Rect::from_min_size(Pos2::new(0.0, 24.0), Vec2::new(18.0, 300.0));
    assert_eq!(
        explorer_width_restored_rect(previous, 236.0),
        Rect::from_min_size(Pos2::new(0.0, 24.0), Vec2::new(236.0, 300.0))
    );
}

#[test]
fn explorer_panel_state_is_scoped_to_each_document_viewport() {
    let context = egui::Context::default();
    let mut raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0))),
        ..Default::default()
    };
    let secondary = egui::ViewportId::from_hash_of(("document-window", 1_u64));
    raw.viewports.insert(secondary, Default::default());
    let mut ids = [None; 2];

    raw.viewport_id = egui::ViewportId::ROOT;
    context
        .run_ui(raw.clone(), |ui| ids[0] = Some(explorer_panel_id(ui.ctx())))
        .drop_without_applying_deltas();
    raw.viewport_id = secondary;
    context
        .run_ui(raw, |ui| ids[1] = Some(explorer_panel_id(ui.ctx())))
        .drop_without_applying_deltas();

    assert_ne!(ids[0], ids[1]);
}

#[test]
fn explorer_panel_clamps_a_stale_tiny_width_to_the_usable_minimum() {
    let context = egui::Context::default();
    context
        .run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0))),
                ..Default::default()
            },
            |ui| {
                let id = explorer_panel_id(ui.ctx());
                ui.ctx().data_mut(|data| {
                    data.insert_persisted(
                        id,
                        egui::PanelState {
                            outer_rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(12.0, 600.0)),
                        },
                    );
                });
                egui::Panel::left(id)
                    .default_size(METRICS.chrome.explorer_default_width)
                    .min_size(METRICS.chrome.explorer_min_width)
                    .show(ui, |_ui| {});
            },
        )
        .drop_without_applying_deltas();

    let width = egui::PanelState::load(&context, explorer_panel_id(&context))
        .unwrap()
        .size()
        .x;
    assert!(width >= METRICS.chrome.explorer_min_width, "{width}");
}

#[test]
fn explorer_sections_split_the_body_budget_without_hiding_headers() {
    let available = 500.0;
    let frame_height = 2.0;
    for open_sections in 1..=ExplorerSection::ALL.len() {
        let body = available_explorer_section_body_height(available, open_sections, frame_height);
        let headers = ExplorerSection::ALL.len() as f32
            * (METRICS.explorer.section_header_height + frame_height);
        let gaps = (ExplorerSection::ALL.len() - 1) as f32 * METRICS.explorer.section_gap;
        assert!((headers + gaps + body * open_sections as f32 - available).abs() < 0.01);
    }
    assert_eq!(
        available_explorer_section_body_height(10.0, 2, frame_height),
        0.0
    );
    assert_eq!(
        available_explorer_section_body_height(available, 0, frame_height),
        0.0
    );
}

#[test]
fn explorer_section_resize_moves_only_the_adjacent_open_split() {
    let open = ExplorerSection::ALL.map(|section| {
        matches!(
            section,
            ExplorerSection::Files | ExplorerSection::Contents | ExplorerSection::Subfiles
        )
    });
    let mut layout = ExplorerSectionLayout::default();
    let before = layout.body_heights(open, 300.0);
    assert!((before[0] - 100.0).abs() < 0.01);
    assert!((before[2] - 100.0).abs() < 0.01);
    assert!((before[3] - 100.0).abs() < 0.01);

    assert!(layout.resize_after(
        open,
        300.0,
        ExplorerOrder::default(),
        ExplorerSection::Files,
        30.0
    ));
    let after = layout.body_heights(open, 300.0);
    assert!((after[0] - 130.0).abs() < 0.01, "{after:?}");
    assert!((after[2] - 70.0).abs() < 0.01, "{after:?}");
    assert!((after[3] - 100.0).abs() < 0.01, "{after:?}");
    assert!((after.iter().sum::<f32>() - 300.0).abs() < 0.01);
}

#[test]
fn explorer_search_is_unicode_case_insensitive_and_retains_ancestors() {
    let leaf = WorkspaceNode {
        name: std::ffi::OsString::from("Résumé.TYP"),
        path: PathBuf::from("/workspace/chapters/Résumé.TYP"),
        relative_path: PathBuf::from("chapters/Résumé.TYP"),
        kind: crate::workspace::WorkspaceNodeKind::File,
        children: Vec::new(),
    };
    let directory = WorkspaceNode {
        name: std::ffi::OsString::from("chapters"),
        path: PathBuf::from("/workspace/chapters"),
        relative_path: PathBuf::from("chapters"),
        kind: crate::workspace::WorkspaceNodeKind::Directory,
        children: vec![leaf.clone()],
    };
    let unrelated = WorkspaceNode {
        name: std::ffi::OsString::from("notes.txt"),
        path: PathBuf::from("/workspace/notes.txt"),
        relative_path: PathBuf::from("notes.txt"),
        kind: crate::workspace::WorkspaceNodeKind::File,
        children: Vec::new(),
    };
    let query = normalize_explorer_query("  RÉSUMÉ  ");

    assert!(workspace_node_matches_query(&leaf, &query));
    assert!(
        workspace_node_matches_query(&directory, &query),
        "the parent directory must remain visible for a matching descendant"
    );
    assert!(!workspace_node_matches_query(&unrelated, &query));
    assert!(workspace_node_matches_query(&unrelated, ""));
}

#[test]
fn hidden_files_skip_query_classification_until_the_section_is_open() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let root = Path::new("/workspace");
    let snapshot = Arc::new(WorkspaceSnapshot {
        root: root.to_owned(),
        nodes: vec![WorkspaceNode {
            name: "main.typ".into(),
            path: root.join("main.typ"),
            relative_path: "main.typ".into(),
            kind: crate::workspace::WorkspaceNodeKind::File,
            children: Vec::new(),
        }],
    });
    let index = ProjectIndex::default();
    let statuses = crate::git::editor::FileStatuses::default();
    let mut harness = Harness::builder()
        .with_size(Vec2::new(320.0, 700.0))
        .build_ui_state(
            |ui, state: &mut (ExplorerPanelState, Arc<WorkspaceSnapshot>)| {
                let _ = explorer_view::show(
                    ui,
                    explorer_view::Input {
                        status: None,
                        root,
                        label: "/workspace",
                        read_only: false,
                        snapshot: Some(&state.1),
                        index: &index,
                        tex_labels: None,
                        history: None,
                        project_kind: DocumentKind::Typst,
                        active: None,
                        preview: None,
                        statuses: &statuses,
                        error: None,
                        order: ExplorerOrder::default(),
                        git_visible: false,
                        tex: false,
                        handwriting: Default::default(),
                    },
                    &mut state.0,
                    &mut crate::handwriting::Drawing::default(),
                    |_| panic!("hidden Git must not be painted"),
                );
            },
            (ExplorerPanelState::default(), snapshot),
        );
    harness.run();
    harness.get_by_label("Files").click();
    harness.run();
    let mut queries = harness.state_mut().0.take_queries();
    queries[ExplorerSection::Files.index()] = "main".into();
    harness.state_mut().0.set_queries(queries);
    harness.run();
    assert_eq!(
        Arc::strong_count(&harness.state().1),
        1,
        "a collapsed Files body must not classify or retain its snapshot"
    );
    assert!(harness.query_by_label("main.typ").is_none());
    harness.get_by_label("Files").click();
    harness.run();
    assert_eq!(Arc::strong_count(&harness.state().1), 2);
    harness.get_by_label("main.typ");
    harness
        .state_mut()
        .0
        .toggle_section_maximized(ExplorerSection::Contents);
    harness.state_mut().0.clear_workspace_filter();
    harness.run();
    assert_eq!(
        Arc::strong_count(&harness.state().1),
        1,
        "maximizing another section must not classify Files"
    );
    assert!(harness.query_by_label("main.typ").is_none());
    assert_eq!(harness.state().0.query(ExplorerSection::Files), "main");
}

#[test]
fn explorer_section_search_sticks_and_does_not_filter_other_sections() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    struct State {
        queries: [String; ExplorerSection::ALL.len()],
        focus: Option<ExplorerSection>,
        active: Option<ExplorerSection>,
    }
    let mut harness = Harness::builder()
        .with_size(Vec2::new(320.0, 440.0))
        .build_ui_state(
            |ui, state: &mut State| {
                let defaults = std::array::from_fn(|i| ExplorerSection::ALL[i].default_open());
                let open = explorer_section_open_states(ui, defaults);
                let result = show_explorer_sections(
                    ui,
                    ExplorerSectionsSpec {
                        files_scroll_owner: egui::Id::new("test-workspace"),
                        order: ExplorerOrder::default(),
                        defaults,
                        open,
                        heights: [120.0; ExplorerSection::ALL.len()],
                        git_visible: false,
                        maximized: None,
                        searches: Some(state.queries.clone()),
                        search_focus: state.focus.take(),
                        header_focus: None,
                        active_search: state.active,
                    },
                    |ui, section| {
                        ui.label(format!("{} body", section.title()));
                    },
                );
                state.queries = result.searches.unwrap();
                state.active = result.focused_search;
            },
            State {
                queries: std::array::from_fn(|_| String::new()),
                focus: Some(ExplorerSection::Files),
                active: None,
            },
        );
    harness.run();
    harness.get_by_label("Find in Files").type_text("needle");
    harness.run();
    assert_eq!(
        harness.state().queries[ExplorerSection::Files.index()],
        "needle"
    );
    assert_eq!(
        harness.state().queries[ExplorerSection::Contents.index()],
        ""
    );
    let search = harness.get_by_label("Find in Files").rect();
    let body = harness.get_by_label("Files body").rect();
    assert!(search.bottom() <= body.top(), "{search:?} {body:?}");
}

#[test]
fn each_searchable_explorer_section_owns_its_find_field() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    for section in ExplorerSection::ALL {
        let mut harness = Harness::builder()
            .with_size(Vec2::new(300.0, 240.0))
            .build_ui(move |ui| {
                let defaults = [true; ExplorerSection::ALL.len()];
                show_explorer_sections(
                    ui,
                    ExplorerSectionsSpec {
                        files_scroll_owner: egui::Id::new("test-workspace"),
                        order: ExplorerOrder::default(),
                        defaults,
                        open: defaults,
                        heights: [100.0; ExplorerSection::ALL.len()],
                        git_visible: true,
                        maximized: Some(section),
                        searches: Some(std::array::from_fn(|_| String::new())),
                        search_focus: section.searchable().then_some(section),
                        header_focus: None,
                        active_search: None,
                    },
                    |ui, _| {
                        ui.label("Section body");
                    },
                );
            });
        harness.run();
        assert_eq!(
            harness
                .query_by_label(&format!("Find in {}", section.title()))
                .is_some(),
            section.searchable(),
            "{section:?}"
        );
    }
}

#[test]
fn find_command_targets_the_selected_explorer_section() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
    app.explorer
        .set_focused_section(Some(ExplorerSection::Tags));
    app.execute_app_command(AppCommand::Find, &context, None);
    assert_eq!(
        app.explorer.take_focus_request(),
        Some(crate::explorer::ExplorerFocusRequest::Search(
            ExplorerSection::Tags
        ))
    );
    assert!(!app.find_bar.visible);
    app.explorer.set_focused_section(None);
    app.execute_app_command(AppCommand::Find, &context, None);
    assert!(app.find_bar.visible);
}

#[test]
fn find_ignores_stale_focus_in_a_hidden_explorer() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
    app.explorer.hide();
    app.explorer
        .set_focused_section(Some(ExplorerSection::Tags));
    app.execute_app_command(AppCommand::Find, &context, None);
    assert!(app.find_bar.visible);
    assert!(app.explorer.take_focus_request().is_none());
}

#[test]
fn explorer_project_sections_preserve_empty_and_filtered_messages() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let index = ProjectIndex::default();
    for (section, empty) in [
        (ExplorerSection::Contents, "No headings"),
        (ExplorerSection::Subfiles, "No included files"),
        (ExplorerSection::Symbols, "No definitions or functions"),
        (ExplorerSection::Packages, "No packages"),
        (ExplorerSection::Tags, "No labels"),
        (ExplorerSection::References, "No references"),
    ] {
        for query in ["", "missing"] {
            let mut harness = Harness::builder().build_ui(|ui| {
                show_project_index_section(
                    ui,
                    section,
                    Path::new("."),
                    &index,
                    DocumentKind::Typst,
                    None,
                    query,
                );
            });
            harness.run();
            harness.get_by_label(if query.is_empty() {
                empty
            } else {
                "No matches"
            });
            if section == ExplorerSection::Packages {
                harness.get_by_label("Browse Typst packages…");
            }
        }
    }
}

#[test]
fn partial_project_index_does_not_add_a_persistent_warning_row() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let project = tempfile::tempdir().unwrap();
    let main = project.path().join("main.typ");
    let partial = analyze_project(project.path(), &main, &BTreeMap::new());
    let warning = partial.warning().unwrap().to_owned();
    let mut harness = Harness::builder()
        .with_size(Vec2::new(200.0, 300.0))
        .build_ui(|ui| {
            show_project_index_section(
                ui,
                ExplorerSection::Contents,
                project.path(),
                &partial,
                DocumentKind::Typst,
                None,
                "no-match",
            );
        });
    harness.run();
    assert!(harness.query_by_label(&warning).is_none());
    harness.get_by_label("No matches");
}

#[test]
fn explorer_section_resize_clamps_to_a_usable_minimum() {
    let open = ExplorerSection::ALL
        .map(|section| matches!(section, ExplorerSection::Files | ExplorerSection::Git));
    let mut layout = ExplorerSectionLayout::default();
    assert!(layout.resize_after(
        open,
        200.0,
        ExplorerOrder::default(),
        ExplorerSection::Files,
        1_000.0
    ));
    let heights = layout.body_heights(open, 200.0);
    assert!((heights[0] - 156.0).abs() < 0.01, "{heights:?}");
    assert!((heights[1] - EXPLORER_SECTION_MIN_BODY_HEIGHT).abs() < 0.01);

    let tiny = layout.body_heights(open, 40.0);
    assert_eq!(tiny, open.map(|visible| if visible { 20.0 } else { 0.0 }));
    assert!(!layout.resize_after(
        open,
        40.0,
        ExplorerOrder::default(),
        ExplorerSection::Files,
        5.0
    ));
}

#[test]
fn explorer_divider_collapses_only_after_deliberate_overshoot() {
    let open = ExplorerSection::ALL
        .map(|section| matches!(section, ExplorerSection::Files | ExplorerSection::Contents));
    let mut layout = ExplorerSectionLayout::default();
    let order = ExplorerOrder::default();
    let (resized, collapsed) = layout.drag_after(open, 200.0, order, ExplorerSection::Files, -55.0);
    assert!(resized);
    assert_eq!(collapsed, None);
    let (_, collapsed) = layout.drag_after(open, 200.0, order, ExplorerSection::Files, -15.0);
    assert_eq!(collapsed, None);
    let (_, collapsed) = layout.drag_after(open, 200.0, order, ExplorerSection::Files, -20.0);
    assert_eq!(collapsed, Some(ExplorerSection::Files));

    let mut layout = ExplorerSectionLayout::default();
    let (_, collapsed) = layout.drag_after(open, 200.0, order, ExplorerSection::Files, 60.0);
    assert_eq!(collapsed, None);
    let (_, collapsed) = layout.drag_after(open, 200.0, order, ExplorerSection::Files, 30.0);
    assert_eq!(collapsed, Some(ExplorerSection::Contents));
    layout.end_drag(ExplorerSection::Files);
    let (_, collapsed) = layout.drag_after(open, 200.0, order, ExplorerSection::Files, 5.0);
    assert_eq!(collapsed, None);
}

#[test]
fn explorer_file_rows_expose_git_status_badges() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let root = Path::new("/project");
    let path = root.join("main.typ");
    let git =
        crate::git::editor::GitEditorState::snapshot_fixture(root, &path, "one\ntwo\nthree", false);
    let nodes = ["main.typ", "references.bib", "clean.typ"].map(|name| WorkspaceNode {
        name: name.into(),
        path: root.join(name),
        relative_path: name.into(),
        kind: crate::workspace::WorkspaceNodeKind::File,
        children: Vec::new(),
    });
    let mut harness = Harness::builder()
        .with_size(Vec2::new(280.0, 240.0))
        .build_ui(move |ui| {
            let mut state = TreeViewState::default();
            let context = ui.ctx().clone();
            TreeView::new(ui.id().with("git-files")).show_state(ui, &mut state, |builder| {
                add_workspace_nodes(builder, &nodes, None, None, &context, None, &git.statuses);
            });
        });
    harness.run();
    for (file, status) in [("main.typ", "M"), ("references.bib", "A")] {
        let file = harness.get_by_label(file).rect();
        let badge = harness.get_by_label(status).rect();
        assert!((file.center().y - badge.center().y).abs() < 1.0);
        assert!(badge.left() > file.right() && badge.right() <= 280.0);
    }
    harness.get_by_label("clean.typ");
}

#[test]
fn explorer_order_controls_move_panels_and_reset_with_aligned_buttons() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let mut harness = Harness::builder()
        .with_size(Vec2::new(340.0, 400.0))
        .build_ui_state(
            |ui, order| {
                install_hover_runtime_config(ui.ctx(), Duration::ZERO);
                settings_panel::show_explorer_order_controls(ui, order);
            },
            ExplorerOrder::default(),
        );
    harness.run();
    let right = harness.get_by_label("Move Files down").rect().right();
    for section in ExplorerSection::ALL {
        let down = harness
            .get_by_label(&format!("Move {} down", section.title()))
            .rect();
        let up = harness
            .get_by_label(&format!("Move {} up", section.title()))
            .rect();
        assert_eq!(down.right(), right);
        assert!(up.right() < down.left());
    }
    harness.get_by_label("Move Files down").click();
    harness.run();
    assert_eq!(
        harness.state().sections()[..2],
        [ExplorerSection::Git, ExplorerSection::Files]
    );
    assert!(harness.get_by_label("Git").rect().top() < harness.get_by_label("Files").rect().top());
    harness.get_by_label("Move References up").click();
    harness.run();
    assert_eq!(harness.state().sections()[6], ExplorerSection::References);
    harness.get_by_label("Reset panel order").click();
    harness.run();
    assert_eq!(*harness.state(), ExplorerOrder::default());
}

#[test]
fn explorer_order_controls_stay_visible_after_an_oversized_settings_row() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let mut harness = Harness::builder()
        .with_size(Vec2::new(360.0, 500.0))
        .build_ui_state(
            |ui, order| {
                ui.allocate_space(Vec2::new(800.0, 20.0));
                settings_panel::show_explorer_order_controls(ui, order);
            },
            ExplorerOrder::default(),
        );
    harness.run();
    for section in ExplorerSection::ALL {
        let down = harness
            .get_by_label(&format!("Move {} down", section.title()))
            .rect();
        assert!(down.right() <= 360.0, "{down:?}");
    }
    harness.get_by_label("Move Files down").click();
    harness.run_steps(2);
    assert_eq!(harness.state().sections()[0], ExplorerSection::Git);
}

#[test]
fn reordered_explorer_keeps_body_identity_and_collapsed_state() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    #[derive(Default)]
    struct State {
        order: ExplorerOrder,
        body_ids: [Option<egui::Id>; ExplorerSection::ALL.len()],
    }
    let mut harness = Harness::builder()
        .with_size(Vec2::new(360.0, 800.0))
        .build_ui_state(
            |ui, state: &mut State| {
                if ui.button("Reorder").clicked() {
                    state.order.move_to(ExplorerSection::References, 0);
                    state.order.move_to(ExplorerSection::Files, 7);
                }
                state.body_ids.fill(None);
                let defaults = [true; ExplorerSection::ALL.len()];
                let open = explorer_section_open_states(ui, defaults);
                show_explorer_sections(
                    ui,
                    ExplorerSectionsSpec {
                        files_scroll_owner: egui::Id::new("test-workspace"),
                        order: state.order,
                        defaults,
                        open,
                        heights: [44.0; ExplorerSection::ALL.len()],
                        git_visible: true,
                        maximized: None,
                        searches: None,
                        search_focus: None,
                        header_focus: None,
                        active_search: None,
                    },
                    |ui, section| {
                        state.body_ids[section.index()] = Some(ui.id());
                        ui.label(format!("{} body", section.title()));
                    },
                );
            },
            State::default(),
        );
    harness.run();
    let identities = harness.state().body_ids;
    assert!(identities.iter().all(Option::is_some));
    harness.get_by_label("Labels").click();
    harness.run();
    assert!(harness.query_by_label("Labels body").is_none());
    harness.get_by_label("Reorder").click();
    harness.run();
    assert!(harness.query_by_label("Labels body").is_none());
    assert!(
        harness.get_by_label("References").rect().top() < harness.get_by_label("Git").rect().top()
    );
    assert!(
        harness.get_by_label("Files").rect().top() > harness.get_by_label("Labels").rect().top()
    );
    for section in ExplorerSection::ALL {
        if section != ExplorerSection::Tags {
            assert_eq!(
                harness.state().body_ids[section.index()],
                identities[section.index()],
                "{section:?} lost body identity"
            );
        }
    }
}

#[test]
fn explorer_maximize_hides_siblings_and_restores_collapsed_states_and_sizes() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    #[derive(Default)]
    struct State {
        panel: ExplorerPanelState,
        layout: ExplorerSectionLayout,
        bounds: [Option<Rect>; ExplorerSection::ALL.len()],
    }
    let mut initial = State::default();
    initial.layout.weights[ExplorerSection::Files.index()] = 2.0;
    initial.layout.weights[ExplorerSection::Contents.index()] = 3.0;
    let weights = initial.layout.weights;
    let mut harness = Harness::builder()
        .with_size(Vec2::new(360.0, 800.0))
        .build_ui_state(
            |ui, state: &mut State| {
                state.bounds.fill(None);
                let defaults = std::array::from_fn(|i| ExplorerSection::ALL[i].default_open());
                let open = explorer_section_open_states(ui, defaults);
                let result = show_explorer_sections(
                    ui,
                    ExplorerSectionsSpec {
                        files_scroll_owner: egui::Id::new("test-workspace"),
                        order: ExplorerOrder::default(),
                        defaults,
                        open,
                        heights: state.layout.body_heights(open, 400.0),
                        git_visible: true,
                        maximized: state.panel.maximized_section(true),
                        searches: None,
                        search_focus: None,
                        header_focus: None,
                        active_search: None,
                    },
                    |ui, section| {
                        state.bounds[section.index()] = Some(ui.max_rect());
                        ui.label(format!("{} body", section.title()));
                    },
                );
                if let Some(section) = result.toggle_maximized {
                    state.panel.toggle_section_maximized(section);
                    ui.ctx().request_repaint();
                }
            },
            initial,
        );
    harness.run();
    let original = harness.state().bounds;
    assert!(harness.query_by_label("Labels body").is_none());
    // A collapsed section can be expanded temporarily without opening it on restore.
    harness.get_by_label("Maximize Labels section").click();
    harness.run();
    harness.get_by_label("Labels body");
    for section in ExplorerSection::ALL {
        if section != ExplorerSection::Tags {
            assert!(harness.query_by_label(section.title()).is_none());
            assert!(harness.state().bounds[section.index()].is_none());
        }
    }
    let bounds = harness.state().bounds[ExplorerSection::Tags.index()].unwrap();
    assert!(
        bounds.height() > 700.0 && bounds.bottom() <= 800.0,
        "{bounds:?}"
    );
    harness.get_by_label("Restore Labels section").click();
    harness.run();
    assert!(harness.query_by_label("Labels body").is_none());
    assert_eq!(harness.state().bounds, original);
    assert_eq!(harness.state().layout.weights, weights);
    harness.get_by_label("Maximize Files section").click();
    harness.run();
    harness.set_size(Vec2::new(280.0, 250.0));
    harness.run();
    let bounds = harness.state().bounds[ExplorerSection::Files.index()].unwrap();
    assert!(
        bounds.bottom() <= 250.0 && bounds.right() <= 280.0,
        "{bounds:?}"
    );
}

#[test]
fn tag_and_reference_panels_have_independent_search_and_navigation() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let root = Path::new("/workspace");
    let main = root.join("main.typ");
    let index = analyze_project(
        root,
        &main,
        &BTreeMap::from([(
            main.clone(),
            "= Chapter <chapter>\nSee @chapter.\n".to_owned(),
        )]),
    );
    for (section, label, other, line) in [
        (ExplorerSection::Tags, "<chapter>", "@chapter", 1),
        (ExplorerSection::References, "@chapter", "<chapter>", 2),
    ] {
        let entries = if section == ExplorerSection::Tags {
            &index.tags
        } else {
            &index.references
        };
        assert!(
            entries
                .iter()
                .any(|entry| reference_entry_matches_query(entry, label))
        );
        let mut harness = Harness::builder()
            .with_size(Vec2::new(360.0, 200.0))
            .build_ui_state(
                |ui, target| {
                    install_hover_runtime_config(ui.ctx(), Duration::ZERO);
                    let outcome = show_project_index_section(
                        ui,
                        section,
                        root,
                        &index,
                        DocumentKind::Typst,
                        None,
                        "",
                    );
                    if outcome.target.is_some() {
                        *target = outcome.target;
                    }
                },
                None::<(PathBuf, usize)>,
            );
        harness.run();
        assert!(harness.query_by_label(other).is_none());
        harness.get_by_label(label).click();
        harness.run();
        assert_eq!(*harness.state(), Some((main.clone(), line)));
    }
}

#[test]
fn tag_references_expand_to_wrapping_line_links_and_navigate() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let root = Path::new("/workspace");
    let main = root.join("main.typ");
    let mut index = ProjectIndex {
        tags: vec![crate::project_index::ReferenceEntry {
            path: main.clone(),
            line: 1,
            label: "<chapter>".into(),
            tex_kind: None,
        }],
        references: (2..=13)
            .map(|line| crate::project_index::ReferenceEntry {
                path: main.clone(),
                line,
                label: "@chapter".into(),
                tex_kind: None,
            })
            .collect(),
        ..ProjectIndex::default()
    };
    index.rebuild_tag_references(false);
    let mut harness = Harness::builder()
        .with_size(Vec2::new(100.0, 200.0))
        .build_ui_state(
            |ui, target| {
                let outcome = show_project_index_section(
                    ui,
                    ExplorerSection::Tags,
                    root,
                    &index,
                    DocumentKind::Typst,
                    None,
                    "",
                );
                if outcome.target.is_some() {
                    *target = outcome.target;
                }
            },
            None::<(PathBuf, usize)>,
        );
    harness.run();
    assert!(harness.query_by_label("2").is_none());
    harness.get_by_label("▸").click();
    harness.run();
    let first = harness.get_all_by_label("2").next().unwrap().rect();
    let last = harness.get_by_label("13").rect();
    assert!(last.top() > first.top(), "{first:?} {last:?}");
    harness.get_all_by_label("2").next().unwrap().click();
    harness.run();
    assert_eq!(*harness.state(), Some((main, 2)));
}

#[test]
fn reordered_explorer_resizes_the_visible_neighbor_and_preserves_other_heights() {
    let mut order = ExplorerOrder::default();
    order.move_to(ExplorerSection::References, 0);
    order.move_to(ExplorerSection::Contents, 1);
    let mut open = [false; ExplorerSection::ALL.len()];
    for section in [
        ExplorerSection::References,
        ExplorerSection::Files,
        ExplorerSection::Tags,
    ] {
        open[section.index()] = true;
    }
    let mut layout = ExplorerSectionLayout::default();
    assert!(layout.resize_after(open, 300.0, order, ExplorerSection::References, 30.0));
    let heights = layout.body_heights(open, 300.0);
    assert!((heights[ExplorerSection::References.index()] - 130.0).abs() < 0.01);
    assert!((heights[ExplorerSection::Files.index()] - 70.0).abs() < 0.01);
    assert!((heights[ExplorerSection::Tags.index()] - 100.0).abs() < 0.01);
}

#[test]
fn gutter_marker_receives_clicks_beside_the_actual_text_editor() {
    use crate::git::repository::diff::{ChangeKind, Hunk, LineChange};
    use egui_kittest::{Harness, kittest::Queryable as _};
    for (source, change, label) in [
        (
            "first\nafter\nthird",
            LineChange {
                lines: 1..2,
                kind: ChangeKind::Modified,
                old_line_count: 1,
                new_line_count: 1,
            },
            "Git change: modified lines 2–2",
        ),
        (
            "",
            LineChange {
                lines: 0..0,
                kind: ChangeKind::Deleted,
                old_line_count: 1,
                new_line_count: 0,
            },
            "Git change: deleted lines at line 1",
        ),
    ] {
        let hunk = Hunk {
            text: "@@ -2 +2 @@\n-before\n+after\n".into(),
            changes: vec![change],
        };
        let mut source = source.to_owned();
        let mut harness = Harness::builder()
            .with_size(Vec2::new(500.0, 260.0))
            .build_ui_state(
                move |ui, clicked| {
                    let output = egui::TextEdit::multiline(&mut source)
                        .code_editor()
                        .frame(egui::Frame::new().inner_margin(egui::Margin {
                            left: 40,
                            right: 4,
                            top: 2,
                            bottom: 2,
                        }))
                        .desired_width(460.0)
                        .show(ui);
                    let line_rows = logical_line_row_ranges(&output.galley.rows);
                    paint_line_numbers(ui, &output, &line_rows, egui::FontId::monospace(14.0));
                    let rows = line_rows
                        .iter()
                        .map(|rows| {
                            output.galley.rows[rows.start]
                                .rect()
                                .union(output.galley.rows[rows.end - 1].rect())
                                .translate(output.galley_pos.to_vec2())
                        })
                        .collect::<Vec<_>>();
                    if let Some(crate::git::editor::view::Action::OpenChunk(index)) =
                        crate::git::editor::view::show_markers(
                            ui,
                            std::slice::from_ref(&hunk),
                            rows.len(),
                            |line| rows.get(line).copied(),
                            output.response.rect.left(),
                        )
                    {
                        *clicked = Some(index);
                    }
                },
                None::<usize>,
            );
        harness.run();
        harness.get_by_label(label).click();
        harness.run();
        assert_eq!(*harness.state(), Some(0));
    }
}

#[test]
fn workspace_tree_state_survives_a_filesystem_refresh() {
    let context = egui::Context::default();
    let root = PathBuf::from("/workspace/project");
    let directory = root.join("chapters");

    context
        .run_ui(Default::default(), |ui| {
            let id = workspace_tree_state_id(ui, &root, false);
            let mut state = TreeViewState::load(ui, id).unwrap_or_default();
            state.set_openness(directory.clone(), true);
            state.store(ui, id);
        })
        .drop_without_applying_deltas();

    // A later filesystem generation renders through the same stable UI
    // identity. Loading it must recover the user's expansion state.
    context
        .run_ui(Default::default(), |ui| {
            let id = workspace_tree_state_id(ui, &root, false);
            let state = TreeViewState::load(ui, id).expect("tree state from prior scan");
            assert_eq!(state.is_open(&directory), Some(true));
        })
        .drop_without_applying_deltas();
}

#[test]
fn imported_file_selection_opens_all_workspace_ancestors() {
    let context = egui::Context::default();
    let root = PathBuf::from("/workspace/project");
    let selected = root.join("chapters/intro/first.typ");

    context
        .run_ui(Default::default(), |ui| {
            let id = workspace_tree_state_id(ui, &root, false);
            let mut state = TreeViewState::default();
            open_workspace_ancestors_for_path(&mut state, &root, &selected);
            state.set_one_selected(selected.clone());
            state.store(ui, id);
        })
        .drop_without_applying_deltas();

    context
        .run_ui(Default::default(), |ui| {
            let id = workspace_tree_state_id(ui, &root, false);
            let state = TreeViewState::load(ui, id).expect("tree state from import");
            assert_eq!(state.is_open(&root.join("chapters")), Some(true));
            assert_eq!(state.is_open(&root.join("chapters/intro")), Some(true));
            assert_eq!(state.selected(), &vec![selected.clone()]);
        })
        .drop_without_applying_deltas();
}

#[test]
fn explorer_section_bodies_start_at_the_section_root() {
    let context = egui::Context::default();
    theme::configure_styles(&context);
    let mut expected_left = None;
    let mut body_left = None;
    context
        .run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(240.0, 180.0))),
                ..Default::default()
            },
            |ui| {
                expected_left = Some(
                    ui.available_rect_before_wrap().left()
                        + theme::explorer_section_frame(ui.style())
                            .total_margin()
                            .left,
                );
                explorer_section(ui, "unindented-section-test", "Files", true, 60.0, |ui| {
                    body_left = Some(ui.available_rect_before_wrap().left())
                });
            },
        )
        .drop_without_applying_deltas();
    assert_eq!(body_left, expected_left);
}

#[test]
fn explorer_section_frames_fit_the_available_height() {
    let context = egui::Context::default();
    theme::configure_styles(&context);
    let mut used_height = 0.0;
    context
        .run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(240.0, 500.0))),
                ..Default::default()
            },
            |ui| {
                ui.spacing_mut().item_spacing.y = METRICS.explorer.section_gap;
                let top = ui.available_rect_before_wrap().top();
                let body_height = explorer_section_body_height(ui);
                for section in ExplorerSection::ALL {
                    explorer_section(
                        ui,
                        section.id(),
                        section.title(),
                        section.default_open(),
                        body_height,
                        |_| {},
                    );
                }
                used_height = ui.min_rect().bottom() - top;
            },
        )
        .drop_without_applying_deltas();
    assert!(used_height <= 500.01, "used {used_height} points");
    assert!(
        used_height >= 490.0,
        "left too much unused space: {used_height}"
    );
}

#[test]
fn view_modes_have_the_requested_panel_matrix() {
    assert!(ViewMode::Code.shows_code());
    assert!(!ViewMode::Code.shows_preview());
    assert!(ViewMode::Split.shows_code());
    assert!(ViewMode::Split.shows_preview());
    assert!(!ViewMode::Preview.shows_code());
    assert!(ViewMode::Preview.shows_preview());
}

#[test]
fn tooltip_bridge_keeps_pointer_transitively_connected_to_the_card() {
    let origin = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(10.0, 10.0));
    let card = Rect::from_min_max(Pos2::new(30.0, 0.0), Pos2::new(80.0, 30.0));
    let geometry = TooltipGeometry {
        identity: 1,
        origin,
        card,
        handoff_apex: origin.center(),
        pointer_inside_viewport: false,
        handoff_until: 0.0,
    };
    assert!(tooltip_region_contains(origin.center(), geometry));
    assert!(tooltip_region_contains(Pos2::new(20.0, 5.0), geometry));
    assert!(tooltip_region_contains(Pos2::new(20.0, 15.0), geometry));
    assert!(tooltip_region_contains(Pos2::new(45.0, 15.0), geometry));
    assert!(!tooltip_region_contains(Pos2::new(90.0, 15.0), geometry));
    assert!(!tooltip_region_contains(Pos2::new(20.0, 25.0), geometry));
}

#[test]
fn tooltip_bridge_ends_at_the_bottom_edge_of_a_lower_card() {
    let origin = Rect::from_min_max(Pos2::new(30.0, 0.0), Pos2::new(50.0, 10.0));
    let card = Rect::from_min_max(Pos2::new(0.0, 30.0), Pos2::new(80.0, 60.0));
    let geometry = TooltipGeometry {
        identity: 1,
        origin,
        card,
        handoff_apex: Pos2::new(40.0, 5.0),
        pointer_inside_viewport: false,
        handoff_until: 0.0,
    };

    assert!(tooltip_region_contains(Pos2::new(5.0, 29.0), geometry));
    assert!(tooltip_region_contains(Pos2::new(75.0, 29.0), geometry));
    assert!(tooltip_region_contains(Pos2::new(40.0, 45.0), geometry));
    assert!(!tooltip_region_contains(Pos2::new(40.0, 60.1), geometry));
}

#[test]
fn tex_glyph_hover_uses_a_close_anchor_and_single_line_padding() {
    let origin = Rect::from_min_size(Pos2::new(200.0, 100.0), Vec2::new(32.0, 20.0));
    let kind = tooltips::tex_hover_kind("Γ\n");
    assert_eq!(kind, TooltipKind::CompactSymbol);
    assert_eq!(
        tooltips::tex_hover_kind("Greek capital letter Gamma"),
        TooltipKind::Markdown
    );
    let frame = tooltips::tooltip_frame_for(&egui::Style::default(), kind);
    assert!(frame.total_margin().sum().y <= 8.0);
    let anchor = tooltips::semantic_hover_anchor(origin, kind);
    assert_eq!(anchor, origin.left_bottom() + Vec2::new(0.0, 2.0));
}

#[test]
fn tooltip_bridge_converts_child_position_to_root_coordinates() {
    let root = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(800.0, 600.0));
    let origin = Rect::from_min_size(Pos2::new(320.0, 130.0), Vec2::new(40.0, 14.0));
    let card = place_native_tooltip_card(
        Rect::from_min_size(Pos2::ZERO, root.size()),
        origin,
        Pos2::new(320.0, 150.0),
        Vec2::new(240.0, 120.0),
        TooltipPlacement::Below,
        8.0,
    );
    let child_position = root.min + card.min.to_vec2();
    assert_eq!(child_position, Pos2::new(420.0, 200.0));
    assert_eq!(card.min, Pos2::new(320.0, 150.0));
    assert!(card.contains(Pos2::new(400.0, 240.0)));
}

#[test]
fn tooltip_below_flips_above_instead_of_covering_a_bottom_edge_source() {
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
    let origin = Rect::from_min_max(Pos2::new(300.0, 540.0), Pos2::new(340.0, 560.0));
    let card = place_native_tooltip_card(
        viewport,
        origin,
        Pos2::new(300.0, 566.0),
        Vec2::new(240.0, 120.0),
        TooltipPlacement::Below,
        8.0,
    );

    assert_eq!(card.min, Pos2::new(300.0, 414.0));
    assert_eq!(card.bottom(), origin.top() - 6.0);
    assert!(!card.intersects(origin));
}

#[test]
fn tooltip_right_flips_left_at_the_viewport_edge() {
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
    let origin = Rect::from_min_max(Pos2::new(750.0, 200.0), Pos2::new(770.0, 220.0));
    let card = place_native_tooltip_card(
        viewport,
        origin,
        Pos2::new(776.0, 200.0),
        Vec2::new(240.0, 120.0),
        TooltipPlacement::Right,
        8.0,
    );

    assert_eq!(card.min, Pos2::new(504.0, 200.0));
    assert_eq!(card.right(), origin.left() - 6.0);
    assert!(!card.intersects(origin));
}

#[test]
fn asset_preview_sizes_are_bounded_and_never_upscaled() {
    let landscape = fit_asset_preview_size([800, 400], Vec2::new(420.0, 300.0));
    assert!((landscape.x - 420.0).abs() < 0.01);
    assert!((landscape.y - 210.0).abs() < 0.01);
    let portrait = fit_asset_preview_size([400, 800], Vec2::new(420.0, 300.0));
    assert!((portrait.x - 150.0).abs() < 0.01);
    assert!((portrait.y - 300.0).abs() < 0.01);
    assert_eq!(
        fit_asset_preview_size([40, 20], Vec2::new(420.0, 300.0)),
        Vec2::new(40.0, 20.0)
    );

    let card = asset_hover_card_size(
        &AssetHoverContent::Loading,
        Vec2::new(180.0, 90.0),
        Vec2::new(16.0, 16.0),
        8.0,
    );
    assert!(card.x <= 164.0);
    assert!(card.y <= 74.0);
}

#[test]
fn stale_asset_thumbnail_results_cannot_replace_the_active_hover() {
    let token = |count| {
        let mut token = crate::asset::ThumbnailToken::default();
        for _ in 0..count {
            token.advance();
        }
        token
    };
    let active = AssetHoverState {
        origin: Rect::from_min_size(Pos2::ZERO, Vec2::splat(10.0)),
        anchor: Pos2::new(0.0, 12.0),
        placement: TooltipPlacement::Below,
        path: PathBuf::from("current.png"),
        kind: DocumentKind::Image,
        opacity: 1.0,
        token: token(9),
        content: AssetHoverContent::Loading,
    };
    let result = |count, path: &str, kind| AssetThumbnailResult {
        token: token(count),
        path: PathBuf::from(path),
        kind,
        output: Err("unused".to_owned()),
    };

    assert!(asset_thumbnail_result_matches(
        Some(&active),
        &result(9, "current.png", DocumentKind::Image)
    ));
    assert!(!asset_thumbnail_result_matches(
        Some(&active),
        &result(8, "current.png", DocumentKind::Image)
    ));
    assert!(!asset_thumbnail_result_matches(
        Some(&active),
        &result(9, "old.png", DocumentKind::Image)
    ));
    assert!(!asset_thumbnail_result_matches(
        None,
        &result(9, "current.png", DocumentKind::Image)
    ));
}

#[test]
fn multiline_editor_asset_range_uses_a_connected_hover_region() {
    let editor = Rect::from_min_max(Pos2::ZERO, Pos2::new(320.0, 180.0));
    let start = Rect::from_min_size(Pos2::new(80.0, 20.0), Vec2::new(1.0, 18.0));
    let end = Rect::from_min_size(Pos2::new(40.0, 56.0), Vec2::new(1.0, 18.0));

    let range = editor_range_rect(editor, start, end);

    assert_eq!(range.left(), editor.left());
    assert_eq!(range.right(), editor.right());
    assert_eq!(range.top(), start.top());
    assert_eq!(range.bottom(), end.bottom());
}

#[test]
fn asset_hover_error_card_keeps_file_and_failure_visible() {
    use egui_kittest::{Harness, kittest::Queryable as _};

    let mut harness = Harness::builder()
        .with_size(Vec2::new(360.0, 144.0))
        .build_ui(|ui| {
            show_asset_hover_contents(
                ui,
                Path::new("assets/missing diagram.pdf"),
                DocumentKind::Pdf,
                &AssetHoverContent::Error("Could not read the PDF".to_owned()),
                Vec2::new(340.0, 124.0),
            );
        });
    harness.run();

    assert!(
        harness
            .query_by_label_contains("missing diagram.pdf")
            .is_some()
    );
    assert!(
        harness
            .query_by_label_contains("Could not read the PDF")
            .is_some()
    );
}

#[test]
fn hovered_asset_row_publishes_a_preview_candidate_after_its_delay() {
    let context = egui::Context::default();
    install_hover_runtime_config(&context, Duration::ZERO);
    let row_rect = std::cell::Cell::new(Rect::NOTHING);
    let draw = |input| {
        context
            .run_ui(input, |ui| {
                let response = ui.add(
                    egui::Label::new("diagram.png")
                        .selectable(false)
                        .sense(Sense::hover()),
                );
                row_rect.set(response.rect);
                offer_asset_hover(
                    &response,
                    response.rect,
                    PathBuf::from("assets/diagram.png"),
                    DocumentKind::Image,
                    TooltipPlacement::Right,
                );
            })
            .drop_without_applying_deltas();
    };
    draw(egui::RawInput::default());
    clear_asset_hover_candidate(&context);
    draw(egui::RawInput {
        events: vec![egui::Event::PointerMoved(row_rect.get().center())],
        ..Default::default()
    });

    let candidate = current_asset_hover_candidate(&context)
        .expect("the hovered asset row should publish a preview candidate");
    assert_eq!(candidate.path, PathBuf::from("assets/diagram.png"));
    assert_eq!(candidate.kind, DocumentKind::Image);
    assert_eq!(candidate.placement, TooltipPlacement::Right);
    assert!(candidate.anchor.x > candidate.origin.right());
    assert_eq!(candidate.opacity, 1.0);
}

#[test]
fn native_popup_content_budget_leaves_room_for_the_rendered_frame() {
    let style = egui::Style::default();
    let frame_margin = theme::tooltip_card_frame(&style).total_margin().sum();
    let content = frame_content_size(Vec2::new(200.0, 100.0), frame_margin);
    assert!(content.x + frame_margin.x <= 200.0);
    assert!(content.y + frame_margin.y <= 100.0);
    assert_eq!(
        frame_content_size(Vec2::splat(1.0), Vec2::splat(4.0)),
        Vec2::splat(1.0)
    );
}

#[test]
fn tooltip_handoff_blocks_competing_hover_targets_until_focus_changes() {
    let geometry = TooltipGeometry {
        identity: 1,
        origin: Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(10.0, 10.0)),
        card: Rect::from_min_max(Pos2::new(30.0, 0.0), Pos2::new(80.0, 30.0)),
        handoff_apex: Pos2::new(5.0, 5.0),
        pointer_inside_viewport: false,
        handoff_until: 0.0,
    };
    assert!(tooltip_handoff_is_active(
        Some(Pos2::new(20.0, 5.0)),
        0.0,
        Some(geometry),
        None,
    ));
    assert!(!tooltip_handoff_blocks(
        true,
        Some(geometry.origin),
        geometry.origin,
    ));
    assert!(tooltip_handoff_blocks(
        true,
        Some(geometry.origin),
        Rect::from_min_max(Pos2::new(100.0, 0.0), Pos2::new(110.0, 10.0)),
    ));

    let mut focused = TooltipInteractionState::new(7);
    focused.observe_focus(true);
    assert!(tooltip_handoff_is_active(
        Some(Pos2::new(500.0, 500.0)),
        0.0,
        None,
        Some(focused),
    ));
    assert!(!tooltip_handoff_blocks(
        true,
        None,
        Rect::from_min_max(Pos2::new(490.0, 490.0), Pos2::new(510.0, 510.0)),
    ));

    let mut dismissed = focused;
    dismissed.dismiss();
    assert!(!tooltip_handoff_is_active(
        Some(Pos2::new(500.0, 500.0)),
        0.0,
        Some(geometry),
        Some(dismissed),
    ));
}

#[test]
fn tooltip_handoff_keeps_competing_targets_blocked_across_the_child_viewport() {
    let origin = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(40.0, 30.0));
    let geometry = TooltipGeometry {
        identity: 2,
        origin,
        // The handoff envelope includes the transparent native viewport;
        // its painted card can be smaller after content-aware shrinking.
        card: Rect::from_min_max(Pos2::new(10.0, 50.0), Pos2::new(220.0, 140.0)),
        handoff_apex: Pos2::new(25.0, 20.0),
        pointer_inside_viewport: false,
        handoff_until: 0.0,
    };
    let pointer = Pos2::new(100.0, 40.0);
    let active = tooltip_handoff_is_active(Some(pointer), 0.0, Some(geometry), None);
    assert!(active);
    assert!(tooltip_handoff_blocks(
        active,
        Some(origin),
        Rect::from_min_max(Pos2::new(90.0, 35.0), Pos2::new(120.0, 55.0)),
    ));
}

#[test]
fn tooltip_handoff_grace_survives_a_transient_pointer_gap() {
    let geometry = TooltipGeometry {
        identity: 3,
        origin: Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(10.0, 10.0)),
        card: Rect::from_min_max(Pos2::new(30.0, 0.0), Pos2::new(80.0, 30.0)),
        handoff_apex: Pos2::new(5.0, 5.0),
        pointer_inside_viewport: false,
        handoff_until: 1.3,
    };
    let pointer = Some(Pos2::new(400.0, 400.0));
    assert!(tooltip_handoff_is_active(
        pointer,
        1.2,
        Some(geometry),
        None
    ));
    assert!(!tooltip_handoff_is_active(
        pointer,
        1.3,
        Some(geometry),
        None
    ));
}

#[test]
fn tooltip_child_pointer_ownership_survives_missing_root_pointer_events() {
    let geometry = TooltipGeometry {
        identity: 4,
        origin: Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(10.0, 10.0)),
        card: Rect::from_min_max(Pos2::new(30.0, 0.0), Pos2::new(80.0, 30.0)),
        handoff_apex: Pos2::new(5.0, 5.0),
        pointer_inside_viewport: true,
        handoff_until: 0.5,
    };
    let refreshed = refresh_tooltip_root_geometry(geometry, None, 5.0);

    assert!(refreshed.pointer_inside_viewport);
    assert!(tooltip_handoff_is_active(None, 5.0, Some(refreshed), None));
    assert!(tooltip_viewport_should_render(
        false,
        false,
        false,
        geometry.identity,
        Some(refreshed),
        None,
    ));

    let replacement = TooltipGeometry {
        identity: 5,
        pointer_inside_viewport: false,
        ..geometry
    };
    assert!(refresh_tooltip_child_geometry(replacement, 4, true).is_none());
    let mut stale_focus = TooltipInteractionState::new(4);
    stale_focus.observe_focus(true);
    assert!(!tooltip_handoff_is_active(
        None,
        5.0,
        Some(replacement),
        Some(stale_focus),
    ));
    assert!(tooltip_viewport_should_render(
        false,
        false,
        true,
        geometry.identity,
        None,
        None,
    ));
}

#[test]
fn tooltip_click_requests_focus_and_defocus_dismisses_it() {
    let identity = 7;
    let state = TooltipInteractionState::new(identity);
    let state = update_tooltip_interaction_state(state, identity, true, Some(false));
    assert!(state.focus_requested());
    assert!(!state.dismissed());

    let state = update_tooltip_interaction_state(state, identity, false, Some(true));
    assert!(state.focused());
    assert!(state.engaged());

    let state = update_tooltip_interaction_state(state, identity, false, Some(false));
    assert!(state.dismissed());
    assert!(!state.focus_requested());
}

#[test]
fn tooltip_focus_shortcut_is_stable() {
    assert_eq!(
        ShortcutBindings::current_defaults().egui(ShortcutAction::PointerTooltip),
        Some(KeyboardShortcut::new(
            Modifiers::COMMAND | Modifiers::SHIFT,
            egui::Key::Space,
        ))
    );
    assert_eq!(
        ShortcutBindings::current_defaults().egui(ShortcutAction::CaretTooltip),
        Some(KeyboardShortcut::new(
            Modifiers::COMMAND | Modifiers::SHIFT,
            egui::Key::K,
        ))
    );
}

#[test]
fn dismissed_tooltip_source_stays_blocked_until_explicitly_rearmed() {
    let context = egui::Context::default();
    context
        .run_ui(Default::default(), |ui| {
            let origin = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::splat(30.0));
            let id = viewport_scoped_id(ui.ctx(), "dismissed-tooltip-origin");
            ui.ctx().data_mut(|data| data.insert_temp(id, origin));
            assert!(native_tooltip_handoff_blocks(ui.ctx(), origin));
            assert!(!native_tooltip_handoff_blocks(
                ui.ctx(),
                origin.translate(Vec2::splat(100.0))
            ));
            ui.ctx().data_mut(|data| data.remove::<Rect>(id));
            assert!(!native_tooltip_handoff_blocks(ui.ctx(), origin));
        })
        .drop_without_applying_deltas();
}

#[test]
fn tooltip_typst_fences_respect_source_and_code_modes() {
    let generic = GenericSyntaxHighlighter::default();
    let mut typst = SyntaxHighlighter::default();
    let keyword = theme::default_syntax_palette(true).keyword;
    let color_at = |job: &egui::text::LayoutJob, byte| {
        job.sections
            .iter()
            .find(|section| section.byte_range.start.0 <= byte && byte < section.byte_range.end.0)
            .expect("highlighted byte should have a layout section")
            .format
            .color
    };

    let source = "#let value = 1";
    let source_job = tooltip_code_job(
        &generic,
        &mut typst,
        source,
        "typst",
        true,
        theme::default_syntax_palette(true),
    )
    .unwrap();
    assert_eq!(source_job.text, source);
    assert_eq!(color_at(&source_job, source.find("let").unwrap()), keyword);

    let code = "let value = 1";
    let code_job = tooltip_code_job(
        &generic,
        &mut typst,
        code,
        "typc",
        true,
        theme::default_syntax_palette(true),
    )
    .unwrap();
    assert_eq!(code_job.text, code);
    assert_eq!(color_at(&code_job, 0), keyword);

    let signature = "let text(body, size: length = 1em, fill: color = black);";
    let signature_job = tooltip_code_job(
        &generic,
        &mut typst,
        signature,
        " TypSt-CoDe ",
        true,
        theme::default_syntax_palette(true),
    )
    .unwrap();
    assert_eq!(signature_job.text, signature);
    assert_eq!(
        color_at(&signature_job, signature.find("let").unwrap()),
        keyword
    );
}

#[test]
fn tooltip_inline_code_closes_without_leaking_its_style() {
    let span = |text: &str, code| MarkdownInlineSpan {
        text: text.to_owned(),
        code,
        bold: false,
        italics: false,
        link: None,
    };
    assert_eq!(
        markdown_inline_spans("The character `#` is invalid"),
        vec![
            span("The character ", false),
            span("#", true),
            span(" is invalid", false),
        ]
    );
    assert_eq!(
        markdown_inline_spans("An `unclosed marker"),
        vec![span("An `unclosed marker", false)]
    );
    assert_eq!(
        markdown_inline_spans("`stars * stay literal`"),
        vec![span("stars * stay literal", true)]
    );
}

#[test]
fn tooltip_markdown_links_hide_destinations_and_preserve_code_literals() {
    assert_eq!(
        markdown_inline_spans("See [stuff](www\\.here.com/path) now"),
        vec![
            MarkdownInlineSpan {
                text: "See ".to_owned(),
                code: false,
                bold: false,
                italics: false,
                link: None,
            },
            MarkdownInlineSpan {
                text: "stuff".to_owned(),
                code: false,
                bold: false,
                italics: false,
                link: Some("https://www.here.com/path".to_owned()),
            },
            MarkdownInlineSpan {
                text: " now".to_owned(),
                code: false,
                bold: false,
                italics: false,
                link: None,
            },
        ]
    );
    assert_eq!(
        markdown_inline_spans("`[literal](https://example.com)`"),
        vec![MarkdownInlineSpan {
            text: "[literal](https://example.com)".to_owned(),
            code: true,
            bold: false,
            italics: false,
            link: None,
        }]
    );
}

#[test]
fn typst_override_toggle_hints_are_stateful_and_compact() {
    assert_eq!(typst_override_state(None), "inherit");
    assert_eq!(typst_override_state(Some(true)), "on");
    assert_eq!(typst_override_state(Some(false)), "off");
    assert_eq!(next_typst_override_state(None), Some(true));
    assert_eq!(next_typst_override_state(Some(true)), Some(false));
    assert_eq!(next_typst_override_state(Some(false)), None);

    let hint = typst_override_toggle_tooltip("B", None);
    assert_eq!(hint, "B: inherit; click to cycle");
    assert!(hint.chars().count() <= 32);
}

#[test]
fn remembered_documents_must_stay_inside_the_canonical_project() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("project");
    let outside = directory.path().join("outside.typ");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("main.typ"), "= Main").unwrap();
    std::fs::write(&outside, "= Outside").unwrap();

    let root = root.canonicalize().unwrap();
    let mut settings = AppSettings::default();
    settings.last_opened_files.insert(
        root.to_str().unwrap().to_owned(),
        root.join("main.typ").display().to_string(),
    );
    assert_eq!(
        remembered_document(&settings, &root),
        Some(root.join("main.typ").canonicalize().unwrap())
    );

    settings.last_opened_files.insert(
        root.to_str().unwrap().to_owned(),
        outside.display().to_string(),
    );
    assert_eq!(remembered_document(&settings, &root), None);
}

#[test]
fn targetless_launch_restores_the_newest_existing_workspace_and_document() {
    let directory = tempfile::tempdir().unwrap();
    let first = directory.path().join("first");
    let second = directory.path().join("second");
    let fallback = directory.path().join("fallback");
    for root in [&first, &second, &fallback] {
        std::fs::create_dir(root).unwrap();
    }
    std::fs::write(first.join("first.typ"), "= First").unwrap();
    std::fs::write(second.join("second.typ"), "= Second").unwrap();
    let first = first.canonicalize().unwrap();
    let second = second.canonicalize().unwrap();
    let mut settings = AppSettings::default();
    settings.remember_workspace(&first);
    settings.remember_workspace(&second);
    settings.last_opened_files.insert(
        second.to_str().unwrap().to_owned(),
        second.join("second.typ").display().to_string(),
    );

    assert_eq!(
        resolve_initial_workspace(&settings, None, &fallback),
        InitialWorkspace {
            root: second.clone(),
            document: Some(second.join("second.typ").canonicalize().unwrap()),
        }
    );
}

#[test]
fn targetless_launch_skips_missing_recents_then_falls_back_to_the_cwd_project() {
    let directory = tempfile::tempdir().unwrap();
    let project = directory.path().join("project");
    let nested = project.join("chapters");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::create_dir(project.join(".git")).unwrap();
    let existing = directory.path().join("existing");
    std::fs::create_dir(&existing).unwrap();
    let existing = existing.canonicalize().unwrap();

    let mut settings = AppSettings {
        recent_workspaces: vec![
            directory.path().join("missing").display().to_string(),
            existing.display().to_string(),
        ],
        ..AppSettings::default()
    };
    assert_eq!(
        resolve_initial_workspace(&settings, None, &nested).root,
        existing
    );

    settings.recent_workspaces.clear();
    assert_eq!(
        resolve_initial_workspace(&settings, None, &nested).root,
        project.canonicalize().unwrap()
    );
}

#[test]
fn explicit_launch_targets_override_workspace_history() {
    let directory = tempfile::tempdir().unwrap();
    let remembered = directory.path().join("remembered");
    let explicit = directory.path().join("explicit");
    let nested = explicit.join("chapters");
    std::fs::create_dir(&remembered).unwrap();
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::create_dir(explicit.join(".git")).unwrap();
    let main = explicit.join("main.typ");
    let chapter = nested.join("one.typ");
    std::fs::write(&main, "= Main").unwrap();
    std::fs::write(&chapter, "= One").unwrap();
    let remembered = remembered.canonicalize().unwrap();
    let explicit = explicit.canonicalize().unwrap();
    let mut settings = AppSettings::default();
    settings.remember_workspace(&remembered);
    settings.last_opened_files.insert(
        explicit.to_str().unwrap().to_owned(),
        main.display().to_string(),
    );

    assert_eq!(
        resolve_initial_workspace(&settings, Some(&explicit), directory.path()),
        InitialWorkspace {
            root: explicit.clone(),
            document: None,
        }
    );
    assert_eq!(
        resolve_initial_workspace(&settings, Some(&chapter), directory.path()),
        InitialWorkspace {
            root: explicit,
            document: Some(chapter.canonicalize().unwrap()),
        }
    );
}

#[test]
fn folder_window_starts_empty_even_with_a_remembered_document() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("remembered.typ");
    fs::write(&path, "= Do not reopen").unwrap();
    let root_path = root.path().canonicalize().unwrap();
    let mut settings = AppSettings::default();
    settings
        .last_opened_files
        .insert(root_path.display().to_string(), path.display().to_string());
    let context = egui::Context::default();
    let mut app = EditorApp::new_secondary(
        &context,
        egui::ViewportId::from_hash_of("folder-window"),
        EditorWindowRequest::Open(root_path.clone()),
        settings,
        CaptureController::disabled_for_tests(),
    );
    assert_eq!(app.workspace_root, root_path);
    assert!(app.tabs.is_empty());
    assert!(app.compile_deadline.is_none());
    assert!(app.tinymist_sync.generation().is_none());
    app.restart_tinymist();
    assert!(app.tinymist_sync.generation().is_none());
    app.new_tab(&context);
    assert_eq!(app.tabs.len(), 1);
}

#[test]
fn revision_versions_saturate_for_lsp() {
    assert_eq!(revision_as_i32(42), 42);
    assert_eq!(revision_as_i32(u64::MAX), i32::MAX);
}

#[test]
fn logical_line_count_preserves_empty_and_trailing_lines() {
    assert_eq!(logical_line_count(""), 1);
    assert_eq!(logical_line_count("a\n"), 2);
    assert_eq!(logical_line_count("a\n\n🙂"), 3);
    assert_eq!(line_index_at_char("first\nsecond", 5), 0);
    assert_eq!(line_index_at_char("first\nsecond", 6), 1);
}

#[test]
fn ui_scale_is_clamped_to_the_supported_interface_range() {
    assert_eq!(ui_scale_factor(75), 0.75);
    assert_eq!(ui_scale_factor(DEFAULT_UI_SCALE_PERCENT), 1.0);
    assert_eq!(ui_scale_factor(150), 1.5);
    assert_eq!(ui_scale_factor(0), 0.75);
    assert_eq!(ui_scale_factor(u16::MAX), 1.5);
}

#[test]
fn preview_status_does_not_report_zero_millisecond_startup_timing() {
    assert_eq!(
        preview_timing_label(DocumentKind::Typst, Duration::ZERO),
        None
    );
    assert_eq!(
        preview_timing_label(DocumentKind::Typst, Duration::from_millis(18)),
        Some("18 ms".to_owned())
    );
    assert_eq!(
        preview_timing_label(DocumentKind::Pdf, Duration::from_millis(18)),
        None
    );
}

#[test]
fn opening_git_from_a_normal_window_reveals_the_explorer() {
    assert!(git_command_opens_explorer(false));
    assert!(!git_command_opens_explorer(true));
}

#[test]
fn hidden_git_section_clears_a_persisted_open_state() {
    let context = egui::Context::default();
    context
        .run_ui(Default::default(), |ui| {
            let id = explorer_section_state_id(ui, "workspace-git");
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                false,
            );
            state.set_open(true);
            state.store(ui.ctx());
            set_explorer_section_open(ui, "workspace-git", false);
            assert!(
                !egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    id,
                    false
                )
                .is_open()
            );
        })
        .drop_without_applying_deltas();
}

#[test]
fn app_popup_guard_only_blocks_root_owned_overlays() {
    assert!(!app_popup_blocked_by_root_overlay(
        false, false, false, false
    ));
    assert!(app_popup_blocked_by_root_overlay(true, false, false, false));
    assert!(app_popup_blocked_by_root_overlay(false, true, false, false));
    assert!(app_popup_blocked_by_root_overlay(false, false, true, false));
    assert!(app_popup_blocked_by_root_overlay(false, false, false, true));
}

#[test]
fn explorer_asset_hover_ends_at_the_visible_panel_edge() {
    let row = Rect::from_min_max(Pos2::new(24.0, 40.0), Pos2::new(420.0, 64.0));
    let panel = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(300.0, 200.0));
    let hover = workspace_asset_hover_rect(row, panel);

    assert_eq!(hover.left(), row.left());
    assert_eq!(hover.right(), panel.right());
    assert_eq!(hover.top(), row.top());
    assert_eq!(hover.bottom(), row.bottom());
}

#[test]
fn active_explorer_entry_keeps_the_inherited_font_size() {
    let context = egui::Context::default();
    let configuration = theme::configure_editor_fonts(
        &context,
        Default::default(),
        Default::default(),
        false,
        500,
        450,
        None,
    );
    theme::configure_ui_font(&context, configuration.weighted_ui_loaded);
    context
        .run_ui(Default::default(), |ui| {
            for size in [11.0, 14.0, 20.0] {
                ui.style_mut()
                    .text_styles
                    .get_mut(&egui::TextStyle::Body)
                    .unwrap()
                    .size = size;
                let (_, regular, _) =
                    workspace_entry_label(RichText::new("document.typ"), false).layout_in_ui(ui);
                let (_, active, _) =
                    workspace_entry_label(RichText::new("document.typ"), true).layout_in_ui(ui);
                assert_eq!(regular.job.sections[0].format.font_id.size, size);
                assert_eq!(active.job.sections[0].format.font_id.size, size);
                assert_eq!(
                    active.job.sections[0].format.font_id.family,
                    theme::strong_ui_font().family
                );
                assert_eq!(regular.size().y, active.size().y);
            }
        })
        .drop_without_applying_deltas();
}

#[test]
fn search_highlights_cover_every_match_and_distinguish_the_selected_one() {
    let mut job = egui::text::LayoutJob::simple(
        "alpha beta alpha".to_owned(),
        theme::editor_font(),
        Color32::WHITE,
        f32::INFINITY,
    );
    let normal = Color32::from_rgba_unmultiplied(1, 2, 3, 48);
    let selected = Color32::from_rgba_unmultiplied(1, 2, 3, 96);
    editor_view::apply_search_highlights(
        &mut job,
        &[0..5, 11..16].map(|range| crate::search::SearchMatch {
            char_range: range.clone(),
            byte_range: range,
        }),
        Some(&(11..16)),
        normal,
        selected,
    );
    job.debug_sanity_check();

    assert_eq!(job.text, "alpha beta alpha");
    assert_eq!(
        job.sections
            .iter()
            .filter(|section| section.format.background == normal)
            .map(|section| section.byte_range.end.0 - section.byte_range.start.0)
            .sum::<usize>(),
        5
    );
    assert_eq!(
        job.sections
            .iter()
            .filter(|section| section.format.background == selected)
            .map(|section| section.byte_range.end.0 - section.byte_range.start.0)
            .sum::<usize>(),
        5
    );
}

#[test]
fn delimiter_highlights_use_character_advances_at_soft_wrap_boundaries() {
    let context = egui::Context::default();
    context
        .run_ui(Default::default(), |ui| {
            let galley = ui.painter().layout(
                "éééééééééééééééééééé()```".into(),
                egui::FontId::monospace(16.0),
                Color32::WHITE,
                40.0,
            );
            assert!(galley.rows.len() > 1);
            let cursor_index = editor_layout::CursorIndex::new(&galley);
            for character in 0..galley.text().chars().count() {
                let rectangles =
                    editor_view::delimiter_rects(&galley, &cursor_index, character..character + 1);
                assert_eq!(rectangles.len(), 1);
                assert!(
                    rectangles[0].width() > 0.0 && rectangles[0].width() < 20.0,
                    "{rectangles:?}"
                );
                assert!(rectangles[0].height() < 30.0);
            }
            let len = galley.text().chars().count();
            let fences = editor_view::delimiter_rects(&galley, &cursor_index, len - 3..len);
            assert!(!fences.is_empty());
            assert!(
                fences
                    .iter()
                    .all(|rect| rect.width() <= 40.0 && rect.height() < 30.0)
            );
        })
        .drop_without_applying_deltas();
}

#[test]
fn settings_search_finds_image_appearance_directly() {
    for query in ["images", "dark image", "invert image"] {
        assert!(
            settings_search_results(query)
                .iter()
                .any(|target| target.label() == "Apply dark page appearance to images"),
            "image appearance control is missing for {query}"
        );
    }
}

#[test]
fn settings_search_indexes_every_visible_setting_label() {
    for query in ["%", "//", ": / %", "  "] {
        assert!(settings_search_results(query).is_empty(), "{query:?}");
    }
    for target in SettingsTarget::ALL {
        assert!(
            settings_search_results(target.label()).contains(&target),
            "missing searchable label {:?}: {}",
            target,
            target.label()
        );
    }
    assert_eq!(
        settings_search_results("auto save delay"),
        vec![SettingsTarget::AutoSaveDelay]
    );
    assert!(settings_search_results("autosave").contains(&SettingsTarget::AutoSave));
    assert_eq!(
        settings_search_results("follow edits"),
        vec![
            SettingsTarget::PreviewFollowEdits,
            SettingsTarget::TexPreviewFollowEdits
        ]
    );
    for query in [
        "TeX follow edits",
        "preserve scroll position",
        "synctex automatic",
    ] {
        assert_eq!(
            settings_search_results(query),
            vec![SettingsTarget::TexPreviewFollowEdits]
        );
    }
    assert_eq!(
        settings_search_results("titlebar"),
        vec![SettingsTarget::TitleBarMenus]
    );
    assert_eq!(
        settings_search_results("custom compiler"),
        vec![SettingsTarget::TypstCompiler]
    );
    assert_eq!(
        settings_search_results("pdfium"),
        vec![SettingsTarget::PreviewBackend]
    );
    assert_eq!(
        settings_search_results("output directory"),
        vec![SettingsTarget::UiScreenshots]
    );
    assert!(settings_search_results("missing setting").is_empty());
}

#[test]
fn settings_highlight_is_targeted_viewport_scoped_and_expires() {
    let context = egui::Context::default();
    let owner = egui::ViewportId::ROOT;
    let other = egui::ViewportId::from_hash_of("other-settings");
    let id = settings_highlight_id(owner);
    context.data_mut(|data| {
        data.insert_temp(
            id,
            (
                SettingsTarget::PreviewBackend,
                Instant::now() + Duration::from_secs(3),
            ),
        )
    });
    assert_eq!(
        settings_highlight(&context, owner),
        Some(SettingsTarget::PreviewBackend)
    );
    assert_eq!(settings_highlight(&context, other), None);
    context.data_mut(|data| {
        data.insert_temp(
            id,
            (
                SettingsTarget::PreviewBackend,
                Instant::now() - Duration::from_secs(1),
            ),
        )
    });
    assert_eq!(settings_highlight(&context, owner), None);
}

#[test]
fn settings_search_routes_to_the_exact_individual_target() {
    let mut pending = Some(SettingsTarget::CodeFontWeight);
    assert!(!take_settings_scroll_target(
        &mut pending,
        SettingsTarget::UiFontWeight
    ));
    assert_eq!(pending, Some(SettingsTarget::CodeFontWeight));
    assert!(take_settings_scroll_target(
        &mut pending,
        SettingsTarget::CodeFontWeight
    ));
    assert_eq!(pending, None);
}

#[test]
fn save_as_format_handoff_waits_for_the_matching_ready_document() {
    let key = DocumentKey {
        owner: tiptoptyp_core::document::WindowSessionId::new(1),
        epoch: 3,
        revision: 7,
    };
    // The destination kind wins: Text -> .typ formats, while Typst ->
    // .txt does not carry the source document's formatting policy across.
    assert_eq!(
        save_as_format_handoff(true, DocumentKind::Typst, key),
        Some(key)
    );
    assert_eq!(
        save_as_format_handoff(false, DocumentKind::Typst, key),
        None
    );
    assert_eq!(save_as_format_handoff(true, DocumentKind::Text, key), None);

    let mut pending = formatting::State::WaitingForSavedDocument(key);
    assert!(!pending.take_ready_saved_document(key, false));
    assert_eq!(pending.saved_document(), Some(key));
    assert!(!pending.take_ready_saved_document(
        DocumentKey {
            owner: tiptoptyp_core::document::WindowSessionId::new(1),
            epoch: 4,
            revision: 7,
        },
        true,
    ));
    assert_eq!(pending.saved_document(), Some(key));
    assert!(pending.take_ready_saved_document(key, true));
    assert_eq!(pending, formatting::State::Idle);
}

#[test]
fn toolbar_shortcut_copy_uses_effective_configured_binding() {
    let mut overrides = crate::shortcuts::ShortcutOverrides::default();
    overrides.set(
        ShortcutAction::Compile,
        Some(ShortcutChord::parse("Primary+Shift+B").unwrap()),
    );
    let bindings = ShortcutBindings::current(&overrides);
    assert_eq!(
        shortcut_tooltip("Compile", &bindings, ShortcutAction::Compile),
        if cfg!(target_os = "macos") {
            "Compile · Cmd+Shift+B"
        } else {
            "Compile · Ctrl+Shift+B"
        }
    );
}

#[test]
fn modified_shortcuts_win_over_their_generic_variants() {
    let shortcuts = ShortcutBindings::current_defaults();
    assert_eq!(
        run_shortcut(Modifiers::COMMAND | Modifiers::ALT, egui::Key::O, |input| {
            consume_shortcut(input, &shortcuts, |command| {
                command_spec(command).menu == CommandMenu::File
            })
        },),
        Some(AppCommand::OpenInNewWindow)
    );
    assert_eq!(
        run_shortcut(
            Modifiers::COMMAND | Modifiers::SHIFT,
            egui::Key::O,
            |input| consume_shortcut(input, &shortcuts, |command| command_spec(command).menu
                == CommandMenu::File),
        ),
        Some(AppCommand::ChangeWorkspaceRoot)
    );
    let replace = shortcuts
        .egui(command_spec(AppCommand::FindReplace).shortcut_action)
        .expect("find/replace has a shortcut");
    assert_eq!(
        run_shortcut(replace.modifiers, replace.logical_key, |input| {
            consume_shortcut(input, &shortcuts, |command| {
                matches!(command, AppCommand::Find | AppCommand::FindReplace)
            })
        },),
        Some(AppCommand::FindReplace)
    );
}

#[test]
fn opening_documents_preserves_an_existing_dialog_in_both_destinations() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    for new_window in [false, true] {
        app.document_workflow.start_dialog(PendingDialog::new(
            DocumentDialogRequest {
                target: DocumentDialogTarget::OpenFolder,
                key: app.document().key(),
            },
            std::future::pending(),
        ));
        app.start_open_dialog(None, new_window);
        assert!(app.document_workflow.has_dialog());
        assert!(app.notice.is_none(), "must not attempt native parenting");
    }
}

#[test]
fn preview_zoom_and_interface_scale_have_distinct_shortcuts() {
    let shortcuts = ShortcutBindings::current_defaults();
    let preview_modifiers = Modifiers::COMMAND | Modifiers::ALT;
    assert_eq!(
        run_shortcut(preview_modifiers, egui::Key::Plus, |input| {
            consume_preview_zoom_shortcut(input, &shortcuts)
        },),
        Some(PreviewZoomAction::In)
    );
    assert_eq!(
        run_shortcut(Modifiers::COMMAND, egui::Key::Plus, |input| {
            consume_preview_zoom_shortcut(input, &shortcuts)
        },),
        None
    );
    assert_eq!(
        run_shortcut(Modifiers::COMMAND, egui::Key::Plus, |input| {
            consume_ui_scale_shortcut(input, &shortcuts)
        },),
        Some(5)
    );
}

#[test]
fn workspace_colors_use_the_same_extension_policy_as_document_detection() {
    fn light_context() -> egui::Context {
        let context = egui::Context::default();
        context.set_theme(egui::Theme::Light);
        context
    }
    assert_eq!(
        workspace_entry_color(Path::new("main.typ"), false, false, &light_context()),
        workspace_entry_color(Path::new("main.TYP"), false, false, &light_context())
    );
    assert_eq!(
        workspace_entry_color(Path::new("main.typ"), false, false, &light_context()),
        workspace_entry_color(Path::new("paper.tex"), false, false, &light_context())
    );
    assert_eq!(
        workspace_entry_color(Path::new("paper.pdf"), false, false, &light_context()),
        workspace_entry_color(Path::new("paper.PDF"), false, false, &light_context())
    );
    assert_eq!(
        workspace_entry_color(Path::new("notes.jsonc"), false, false, &light_context()),
        theme::default_syntax_palette(false).plain
    );
    assert_eq!(
        workspace_entry_color(Path::new("favicon.ico"), false, false, &light_context()),
        theme::default_palette(false).info
    );
    let category = Color32::from_rgb(8, 20, 36);
    let strong = Color32::from_rgb(245, 244, 240);
    assert_eq!(
        workspace_entry_resolved_color(category, false, strong),
        category
    );
    assert_eq!(
        workspace_entry_resolved_color(category, true, strong),
        strong
    );
}

#[test]
fn problems_row_double_click_dispatches_only_located_diagnostics() {
    let located = Diagnostic {
        correction: None,
        provider: None,
        severity: DiagnosticSeverity::Error,
        source: DiagnosticSource::File(PathBuf::from("chapter.typ")),
        location: Some(DiagnosticLocation {
            line: 17,
            column: 4,
        }),
        message: "expected expression".to_owned(),
        details: Vec::new(),
    };
    assert_eq!(problem_row_jump_target(&located, false), None);
    assert_eq!(problem_row_jump_target(&located, true), Some(located));

    let unlocated = Diagnostic {
        correction: None,
        provider: None,
        severity: DiagnosticSeverity::Error,
        source: DiagnosticSource::Global,
        location: None,
        message: "compiler unavailable".to_owned(),
        details: Vec::new(),
    };
    assert_eq!(problem_row_jump_target(&unlocated, true), None);
}

#[test]
fn problems_row_detects_a_real_pointer_double_click_without_covering_its_text() {
    let context = egui::Context::default();
    let jumped = std::cell::Cell::new(false);
    let row_rect = std::cell::Cell::new(Rect::NOTHING);
    let run_frame = |time: f64, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 100.0))),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ui| {
            let response =
                ui.add(egui::Label::new("selectable diagnostic message").selectable(true));
            row_rect.set(response.rect);
            jumped.set(jumped.get() || problem_row_double_clicked(&response));
        });
        output.textures_delta.clear();
    };

    run_frame(0.0, Vec::new());
    let position = row_rect.get().center();
    for (time, pressed) in [(0.01, true), (0.02, false), (0.03, true), (0.04, false)] {
        run_frame(
            time,
            vec![egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            }],
        );
    }

    assert!(jumped.get());
}

#[test]
fn status_timestamps_are_explicitly_utc_and_wrap_at_midnight() {
    assert_eq!(utc_timestamp_from_unix_seconds(0), "00:00:00Z");
    assert_eq!(utc_timestamp_from_unix_seconds(3_661), "01:01:01Z");
    assert_eq!(utc_timestamp_from_unix_seconds(86_401), "00:00:01Z");
}

#[test]
fn interface_scale_preserves_native_display_density() {
    for density in [1.0, 2.0] {
        let context = egui::Context::default();
        let mut input = egui::RawInput::default();
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(density);
        context
            .run_ui(input.clone(), |ui| apply_ui_scale(ui.ctx(), 125))
            .textures_delta
            .clear();
        context
            .run_ui(input, |ui| {
                assert_eq!(ui.ctx().zoom_factor(), 1.25);
                assert_eq!(ui.ctx().pixels_per_point(), density * 1.25);
            })
            .textures_delta
            .clear();
    }
}

#[test]
fn toggle_line_comments_handles_selected_lines_and_round_trips() {
    let source = "  alpha\n\tbeta\n\n  gamma";
    let selected = 2..source.chars().count();
    let CommentChange {
        source: commented,
        selection: mapped,
        ..
    } = toggle_line_comments(source, selected.clone(), selected.end, "// ").unwrap();
    assert_eq!(commented, "  // alpha\n\t// beta\n\n  // gamma");
    assert_eq!(mapped, 5..commented.chars().count());

    let CommentChange {
        source: restored,
        selection: restored_range,
        ..
    } = toggle_line_comments(&commented, mapped.clone(), mapped.end, "// ").unwrap();
    assert_eq!(restored, source);
    assert_eq!(restored_range, selected);
}

#[test]
fn toggle_line_comments_uses_the_cursor_line_for_an_empty_selection() {
    let source = "one\ntwo\nthree";
    let CommentChange {
        source: commented,
        selection: cursor,
        ..
    } = toggle_line_comments(source, 5..5, 5, "// ").unwrap();
    assert_eq!(commented, "one\n// two\nthree");
    assert_eq!(cursor, 8..8);
}

#[test]
fn toggle_line_comments_round_trips_blank_caret_lines() {
    for prefix in ["% ", "// "] {
        for (source, cursor, expected) in [
            ("", 0, prefix.to_owned()),
            ("one\n\ntwo", 4, format!("one\n{prefix}\ntwo")),
            ("one\n  ", 6, format!("one\n  {prefix}")),
            ("one\r\n\r\ntwo", 5, format!("one\r\n{prefix}\r\ntwo")),
        ] {
            let changed = toggle_line_comments(source, cursor..cursor, cursor, prefix).unwrap();
            assert_eq!(changed.source, expected);
            assert_eq!(changed.lines, 1);
            let restored = toggle_line_comments(
                &changed.source,
                changed.selection.clone(),
                changed.selection.end,
                prefix,
            )
            .unwrap();
            assert_eq!(restored.source, source);
            assert_eq!(restored.selection, cursor..cursor);
        }
    }
}

#[test]
fn toggle_line_comments_preserves_indent_unicode_cursor_and_tex_prefix() {
    for (source, prefix, expected, cursor) in [
        ("  λ + x", "// ", "  // λ + x", 2),
        ("\t\talpha", "% ", "\t\t% alpha", 2),
    ] {
        let CommentChange {
            source: commented,
            selection: mapped,
            ..
        } = toggle_line_comments(source, cursor..cursor, cursor, prefix).unwrap();
        assert_eq!(commented, expected);
        let CommentChange {
            source: restored,
            selection: range,
            ..
        } = toggle_line_comments(&commented, mapped.clone(), mapped.end, prefix).unwrap();
        assert_eq!(restored, source);
        assert_eq!(range, cursor..cursor);
    }
}

#[test]
fn toggle_line_comments_includes_the_active_cursor_line_at_column_zero() {
    for prefix in ["// ", "% "] {
        let source = "one\ntwo\nthree";
        let CommentChange {
            source: commented,
            selection: mapped,
            ..
        } = toggle_line_comments(source, 0..4, 4, prefix).unwrap();
        assert_eq!(commented, format!("{prefix}one\n{prefix}two\nthree"));
        let CommentChange {
            source: restored,
            selection: restored_range,
            ..
        } = toggle_line_comments(&commented, mapped.clone(), mapped.end, prefix).unwrap();
        assert_eq!(restored, source);
        assert_eq!(restored_range, 0..4);
    }
}

#[test]
fn toggle_line_comments_includes_a_blank_active_endpoint_but_skips_other_blank_lines() {
    for source in ["one\n", "one\n  ", "one\n\ntwo\n"] {
        let end = source.chars().count();
        let CommentChange {
            source: commented,
            selection: mapped,
            ..
        } = toggle_line_comments(source, 0..end, end, "// ").unwrap();
        let expected = match source {
            "one\n" => "// one\n// ",
            "one\n  " => "// one\n  // ",
            _ => "// one\n\n// two\n// ",
        };
        assert_eq!(commented, expected);
        let CommentChange {
            source: restored,
            selection: range,
            ..
        } = toggle_line_comments(&commented, mapped.clone(), mapped.end, "// ").unwrap();
        assert_eq!(restored, source);
        assert_eq!(range, 0..end);
    }
}

#[test]
fn toggle_line_comments_does_not_include_a_column_zero_anchor_line() {
    let CommentChange {
        source: commented,
        selection: mapped,
        ..
    } = toggle_line_comments("one\ntwo\nthree", 0..4, 0, "// ").unwrap();
    assert_eq!(commented, "// one\ntwo\nthree");
    assert_eq!(mapped, 3..7);
    let CommentChange {
        source: restored,
        selection: mapped_back,
        ..
    } = toggle_line_comments(&commented, mapped.clone(), mapped.start, "// ").unwrap();
    assert_eq!(restored, "one\ntwo\nthree");
    assert_eq!(mapped_back, 0..4);
}

#[test]
fn short_editor_surface_fills_tall_and_narrow_viewports() {
    for viewport in [
        Rect::from_min_size(Pos2::new(12.0, 18.0), Vec2::new(640.0, 900.0)),
        Rect::from_min_size(Pos2::new(3.0, 7.0), Vec2::new(42.0, 511.0)),
    ] {
        let short_document = Rect::from_min_size(viewport.min, Vec2::new(viewport.width(), 84.0));
        let surface = editor_surface_rect(short_document, viewport);

        assert_eq!(surface.left(), viewport.left());
        assert_eq!(surface.right(), viewport.right());
        assert_eq!(surface.top(), viewport.top());
        assert_eq!(surface.bottom(), viewport.bottom());
    }
}

#[test]
fn sticky_context_geometry_stays_at_the_editor_top() {
    let viewport = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(600.0, 400.0));
    let without_find = sticky_context_overlay_geometry(viewport, None).unwrap();
    assert_eq!(without_find.anchor, viewport.left_top());
    assert_eq!(without_find.width, viewport.width());
    assert_eq!(without_find.max_height, 180.0);

    let find = Rect::from_min_size(Pos2::new(18.0, 28.0), Vec2::new(360.0, 76.0));
    let at_editor_top = sticky_context_overlay_geometry(viewport, Some(find)).unwrap();
    assert_eq!(at_editor_top.anchor, viewport.left_top());
    assert_eq!(at_editor_top.width, viewport.width());

    let unrelated = Rect::from_min_size(Pos2::new(800.0, 28.0), Vec2::new(100.0, 76.0));
    assert_eq!(
        sticky_context_overlay_geometry(viewport, Some(unrelated)),
        Some(without_find)
    );
}

#[test]
fn sticky_context_uses_the_editor_gutter_and_a_bottom_only_shadow() {
    let galley_x = 132.0;
    assert_eq!(
        editor_gutter_geometry(galley_x),
        EditorGutterGeometry {
            line_number_right: galley_x - METRICS.editor.line_number_right_gap,
            separator_x: galley_x - 0.25,
        }
    );

    let viewport = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(600.0, 400.0));
    let overlay = Rect::from_min_size(viewport.min, Vec2::new(viewport.width(), 24.0));
    let clip = sticky_context_shadow_clip(overlay, viewport);
    assert_eq!(clip.top(), overlay.bottom());
    assert_eq!(clip.left(), viewport.left());
    assert_eq!(clip.right_bottom(), viewport.right_bottom());
    let cover = sticky_context_opaque_cover(overlay, viewport);
    assert_eq!(cover.min, overlay.min);
    assert_eq!(cover.right(), overlay.right());
    assert_eq!(
        cover.bottom(),
        overlay.bottom() + STICKY_CONTEXT_BOTTOM_COVER
    );

    for dark_mode in [false, true] {
        let shadow = sticky_context_shadow(dark_mode);
        assert_eq!(shadow.offset, [0, 2]);
        assert_eq!(shadow.spread, 0);
        assert!(shadow.blur > 0);
        assert!(shadow.color.a() > 0);
    }
}

#[test]
fn sticky_context_rows_activate_at_successive_stack_boundaries() {
    let row_tops = [0.0, 20.0, 40.0, 60.0, 80.0, 100.0, 120.0];
    let anchor_at_boundary = |boundary: f32| row_tops.iter().rposition(|top| *top <= boundary);
    let stack = |anchor| match anchor {
        0..=1 => StickyContextStackProbe {
            signature: vec![(1, 0)],
            height: 20.0,
        },
        2..=3 => StickyContextStackProbe {
            signature: vec![(1, 0), (3, 20)],
            height: 40.0,
        },
        _ => StickyContextStackProbe {
            signature: vec![(1, 0), (3, 20), (5, 40)],
            height: 60.0,
        },
    };
    let anchor_at = |viewport_top| {
        sticky_context_stacked_scroll_anchor(viewport_top, 180.0, anchor_at_boundary, stack)
    };

    assert_eq!(anchor_at(-0.5), None);
    assert_eq!(anchor_at(0.0), Some(1));
    assert_eq!(anchor_at(19.5), Some(1));
    assert_eq!(
        anchor_at(20.0),
        Some(3),
        "row two must join when it reaches the bottom of sticky row one"
    );
    assert_eq!(
        anchor_at(40.0),
        Some(5),
        "row three must join at the bottom of the first two sticky rows"
    );

    assert!(!sticky_context_row_reached_boundary(40.0, 20.0, 19.5));
    assert!(sticky_context_row_reached_boundary(40.0, 20.0, 20.0));
    assert!(sticky_context_row_reached_boundary(40.0, 20.5, 20.0));
}

#[test]
fn sticky_context_resolver_retains_a_multiline_scalar_definition() {
    let source = "#let a(\nb,\nc,\n) = 2\nordinary";
    let lines = source.split_inclusive('\n').collect::<Vec<_>>();
    let line_char_counts = lines
        .iter()
        .map(|line| line.chars().count())
        .collect::<Vec<_>>();
    let logical_lines = (0..line_char_counts.len())
        .map(|line| line..line + 1)
        .collect::<Vec<_>>();
    let line_tops = (0..line_char_counts.len())
        .map(|line| line as f32 * 20.0)
        .collect::<Vec<_>>();
    let scroll_lines = sticky_context_scroll_lines(
        &logical_lines,
        |row| line_tops.get(row).copied(),
        |row| line_char_counts.get(row).copied(),
        |row| lines.get(row).map(|line| line.ends_with('\n')),
    )
    .unwrap();
    let ordinary_anchor = sticky_context_scroll_anchor(&scroll_lines, 80.0).unwrap();
    assert!(sticky_context_rows(source, ordinary_anchor).is_empty());

    let resolved = sticky_context_stacked_scroll_anchor(
        0.0,
        180.0,
        |boundary| sticky_context_scroll_anchor(&scroll_lines, boundary),
        |anchor| {
            let rows = sticky_context_rows(source, anchor);
            StickyContextStackProbe {
                signature: rows.iter().map(|row| (row.line, row.char_index)).collect(),
                height: rows.len() as f32 * 20.0,
            }
        },
    )
    .unwrap();
    assert_eq!(
        sticky_context_rows(source, resolved)
            .iter()
            .map(|row| row.text.as_str())
            .collect::<Vec<_>>(),
        ["#let a(", "b,", "c,", ") = 2"]
    );
}

#[test]
fn sticky_context_resolver_adopts_a_shallower_sibling_path() {
    let source = "= Old\n== Nested\nold body\n= New\nnew body";
    let old_body = source[..source.find("old body").unwrap()].chars().count();
    let new_heading = source[..source.find("= New").unwrap()].chars().count() + 4;
    let old_rows = sticky_context_rows(source, old_body);
    let new_rows = sticky_context_rows(source, new_heading);
    assert_eq!(
        old_rows
            .iter()
            .map(|row| row.text.as_str())
            .collect::<Vec<_>>(),
        ["= Old", "== Nested"]
    );
    assert_eq!(
        new_rows
            .iter()
            .map(|row| row.text.as_str())
            .collect::<Vec<_>>(),
        ["= New"]
    );

    let resolved = sticky_context_stacked_scroll_anchor(
        0.0,
        180.0,
        |boundary| Some(usize::from(boundary >= 40.0)),
        |anchor| {
            let rows = if anchor == 0 { &old_rows } else { &new_rows };
            StickyContextStackProbe {
                signature: rows.iter().map(|row| (row.line, row.char_index)).collect(),
                height: rows.len() as f32 * 20.0,
            }
        },
    );
    assert_eq!(resolved, Some(1));
}

#[test]
fn sticky_context_snapshot_fixture_scrolls_past_its_line_six_heading() {
    let lines = STICKY_CONTEXT_SNAPSHOT_SOURCE.lines().collect::<Vec<_>>();
    assert_eq!(lines.get(5), Some(&"= Running todo list"));
    assert_eq!(lines.get(6), Some(&"== Active subsection"));
    assert_eq!(lines.get(7), Some(&"#let review("));
    assert_eq!(lines.get(10), Some(&") = 2"));
    assert!(
        lines.len() as f32 * theme::TYPE.content
            > METRICS.chrome.main_size.y + STICKY_CONTEXT_SNAPSHOT_SCROLL_OFFSET,
        "the fixture must remain tall enough for the forced offset"
    );
    const {
        assert!(
            STICKY_CONTEXT_SNAPSHOT_SCROLL_OFFSET > 11.0 * theme::TYPE.content,
            "the multiline definition must have crossed the viewport top"
        );
    }
    let initializer_byte = STICKY_CONTEXT_SNAPSHOT_SOURCE.find(") = 2").unwrap() + ") = ".len();
    let initializer_char = STICKY_CONTEXT_SNAPSHOT_SOURCE[..initializer_byte]
        .chars()
        .count();
    assert_eq!(
        sticky_context_rows(STICKY_CONTEXT_SNAPSHOT_SOURCE, initializer_char)
            .iter()
            .map(|row| row.text.as_str())
            .collect::<Vec<_>>(),
        [
            "= Running todo list",
            "== Active subsection",
            "#let review(",
            "task,",
            "state,",
            ") = 2",
        ]
    );
    assert_eq!(
        source_editor_snapshot_scroll_offset(Some(UiSnapshotScene::StickyContext)),
        Some(STICKY_CONTEXT_SNAPSHOT_SCROLL_OFFSET)
    );
    assert_eq!(
        source_editor_snapshot_scroll_offset(Some(UiSnapshotScene::Main)),
        None
    );
    assert_eq!(source_editor_snapshot_scroll_offset(None), None);

    let mut document = DocumentSession::new(
        tiptoptyp_core::document::WindowSessionId::new(1),
        "old source",
        DocumentKind::Typst,
    );
    document.set_history_reset(false);
    let revision = document.revision();
    assert!(prepare_sticky_context_snapshot_document(&mut document));
    assert_eq!(document.source(), STICKY_CONTEXT_SNAPSHOT_SOURCE);
    assert_eq!(document.revision(), revision + 1);
    assert!(
        document.reset_editor_history,
        "show_editor must reset the deterministic scene caret to character zero"
    );
    assert!(!prepare_sticky_context_snapshot_document(&mut document));
}

#[test]
fn snapshot_capture_close_is_not_blocked_by_ephemeral_scene_edits() {
    assert!(!close_request_requires_confirmation(
        true, true, false, true
    ));
    assert!(close_request_requires_confirmation(
        true, true, false, false
    ));
    assert!(!close_request_requires_confirmation(
        false, true, false, false
    ));
    assert!(!close_request_requires_confirmation(
        true, false, false, false
    ));
    assert!(!close_request_requires_confirmation(
        true, true, true, false
    ));
}

#[test]
fn sticky_context_click_targets_the_rows_exact_source_character() {
    let row = StickyContextRow {
        kind: StickyContextKind::Function,
        line: 12,
        char_index: 137,
        end_line: 20,
        text: "#let render(body) = {".to_owned(),
    };
    assert_eq!(sticky_context_jump_target(&row, false), None);
    assert_eq!(sticky_context_jump_target(&row, true), Some(137));
}

#[test]
fn sticky_context_activates_at_the_scroll_boundary_not_the_caret() {
    let source = "intro\n= Section\nbody\n";
    let logical_lines = [0..1, 1..2, 2..3];
    let visual_tops = [8.0, 32.0, 56.0];
    let visual_char_counts = [6, 10, 5];
    let visual_newlines = [true, true, true];
    let scroll_lines = sticky_context_scroll_lines(
        &logical_lines,
        |row| visual_tops.get(row).copied(),
        |row| visual_char_counts.get(row).copied(),
        |row| visual_newlines.get(row).copied(),
    )
    .unwrap();
    let anchor_at = |viewport_top| sticky_context_scroll_anchor(&scroll_lines, viewport_top);

    assert_eq!(anchor_at(7.5), None);
    assert_eq!(anchor_at(8.0), Some(4));
    assert!(sticky_context_rows(source, anchor_at(31.5).unwrap()).is_empty());

    let section_anchor = anchor_at(32.0).unwrap();
    assert_eq!(section_anchor, "intro\n= Section".chars().count() - 1);
    assert_eq!(
        sticky_context_rows(source, section_anchor)
            .iter()
            .map(|row| row.text.as_str())
            .collect::<Vec<_>>(),
        ["= Section"]
    );
    assert_eq!(
        sticky_context_rows(source, anchor_at(80.0).unwrap())
            .iter()
            .map(|row| row.text.as_str())
            .collect::<Vec<_>>(),
        ["= Section"]
    );
}

#[test]
fn sticky_context_is_pushed_out_continuously_at_its_ending_boundary() {
    assert_eq!(sticky_context_push_offset(64.0, 20.0, 40.0), 0.0);
    assert_eq!(sticky_context_push_offset(55.0, 20.0, 40.0), -5.0);
    assert_eq!(sticky_context_push_offset(40.0, 20.0, 40.0), -20.0);
    assert_eq!(sticky_context_push_offset(20.0, 20.0, 40.0), -40.0);
}

#[test]
fn later_sticky_context_slides_under_the_rows_that_remain() {
    let rows = [
        StickyContextMotionRow {
            end_line: 10,
            height: 20.0,
        },
        StickyContextMotionRow {
            end_line: 5,
            height: 20.0,
        },
    ];
    let layout = sticky_context_motion_layout(&rows, 0.0, |line| match line {
        10 => Some(100.0),
        5 => Some(30.0),
        _ => None,
    });

    assert_eq!(
        layout.rows,
        [
            StickyContextMotion {
                offset: 0.0,
                clip_top: 0.0,
            },
            StickyContextMotion {
                offset: -10.0,
                clip_top: 20.0,
            },
        ]
    );
    assert_eq!(layout.visible_bottom, 30.0);
}

#[test]
fn sticky_contexts_with_one_ending_boundary_slide_away_as_a_cohort() {
    let rows = [
        StickyContextMotionRow {
            end_line: 5,
            height: 20.0,
        },
        StickyContextMotionRow {
            end_line: 5,
            height: 20.0,
        },
    ];
    let layout = sticky_context_motion_layout(&rows, 0.0, |_| Some(30.0));

    assert_eq!(
        layout.rows,
        [
            StickyContextMotion {
                offset: -10.0,
                clip_top: 0.0,
            },
            StickyContextMotion {
                offset: -10.0,
                clip_top: 0.0,
            },
        ]
    );
    assert_eq!(layout.visible_bottom, 30.0);
}

#[test]
fn sticky_context_scroll_anchor_uses_the_first_row_of_a_wrapped_line() {
    let source = "intro\n= A deliberately long section\nbody\n";
    let section_chars = "= A deliberately long section\n".chars().count();
    let logical_lines = [0..1, 1..3, 3..4];
    let visual_tops = [8.0, 32.0, 52.0, 72.0];
    let visual_char_counts = [6, 12, section_chars - 12, 5];
    let visual_newlines = [true, false, true, true];
    let scroll_lines = sticky_context_scroll_lines(
        &logical_lines,
        |row| visual_tops.get(row).copied(),
        |row| visual_char_counts.get(row).copied(),
        |row| visual_newlines.get(row).copied(),
    )
    .unwrap();
    let anchor_at = |viewport_top| sticky_context_scroll_anchor(&scroll_lines, viewport_top);

    assert_eq!(anchor_at(31.5), Some(4));
    assert_eq!(
        anchor_at(32.0),
        Some("intro\n= A deliberately long section".chars().count() - 1)
    );
    assert_eq!(anchor_at(52.0), anchor_at(32.0));
    assert_eq!(
        anchor_at(72.0),
        Some("intro\n= A deliberately long section\nbody".chars().count() - 1)
    );
    assert_eq!(
        sticky_context_rows(source, anchor_at(52.0).unwrap())
            .iter()
            .map(|row| row.text.as_str())
            .collect::<Vec<_>>(),
        ["= A deliberately long section"]
    );
}

#[test]
fn sticky_context_scroll_anchor_builds_parser_derived_ancestor_stacks() {
    let source = "= Outer\nintro\n== Inner\n#let render(body) = {\n  body\n}\n";
    let logical_lines = [0..1, 1..2, 2..3, 3..4, 4..5, 5..6];
    let visual_tops = [0.0, 20.0, 40.0, 60.0, 80.0, 100.0];
    let visual_char_counts = source
        .split_inclusive('\n')
        .map(str::chars)
        .map(Iterator::count)
        .collect::<Vec<_>>();
    let visual_newlines = [true; 6];
    let scroll_lines = sticky_context_scroll_lines(
        &logical_lines,
        |row| visual_tops.get(row).copied(),
        |row| visual_char_counts.get(row).copied(),
        |row| visual_newlines.get(row).copied(),
    )
    .unwrap();
    let anchor_at =
        |viewport_top| sticky_context_scroll_anchor(&scroll_lines, viewport_top).unwrap();
    let row_text_at = |viewport_top| {
        sticky_context_rows(source, anchor_at(viewport_top))
            .into_iter()
            .map(|row| row.text)
            .collect::<Vec<_>>()
    };

    assert_eq!(row_text_at(20.0), ["= Outer"]);
    assert_eq!(row_text_at(40.0), ["= Outer", "== Inner"]);
    assert_eq!(
        row_text_at(60.0),
        ["= Outer", "== Inner", "#let render(body) = {"]
    );
}

#[test]
fn wrapped_visual_rows_map_back_to_logical_lines() {
    assert_eq!(
        logical_line_row_ranges_from_breaks([false, false, true, false, true, false]),
        vec![0..3, 3..5, 5..6]
    );
    assert_eq!(logical_line_row_ranges_from_breaks([false]), vec![0..1]);
    assert!(logical_line_row_ranges_from_breaks([]).is_empty());
}

#[test]
fn text_edit_wrap_keeps_the_exact_unicode_source_mapping() {
    fn layout(wrap: bool) -> (usize, String, usize) {
        let context = egui::Context::default();
        let _ = theme::configure_editor_fonts(
            &context,
            theme::FontRequest::default(),
            theme::FontRequest::default(),
            false,
            theme::FONT_WEIGHT_NORMAL,
            theme::FONT_WEIGHT_NORMAL,
            None,
        );
        let mut source =
            "A deliberately long Typst markup line with 🦀 unicode that must wrap cleanly.\n#let x = 1"
                .to_owned();
        let source_chars = source.chars().count();
        let mut rows = 0;
        let mut laid_out = String::new();
        let mut end = 0;
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(180.0, 300.0))),
                    ..Default::default()
                },
                |ui| {
                    ui.set_max_width(180.0);
                    let mut layouter =
                        |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, wrap_width: f32| {
                            let mut job = egui::text::LayoutJob::simple(
                                buffer.as_str().to_owned(),
                                theme::editor_font(),
                                Color32::WHITE,
                                if wrap { wrap_width } else { f32::INFINITY },
                            );
                            job.break_on_newline = true;
                            ui.fonts_mut(|fonts| fonts.layout_job(job))
                        };
                    let output = egui::TextEdit::multiline(&mut source)
                        .desired_width(180.0)
                        .layouter(&mut layouter)
                        .show(ui);
                    rows = output.galley.rows.len();
                    laid_out = output.galley.text().to_owned();
                    end = output.galley.end().index.0;
                },
            )
            .drop_without_applying_deltas();
        assert_eq!(end, source_chars);
        (rows, laid_out, source_chars)
    }

    let (wrapped_rows, wrapped_text, _) = layout(true);
    let (unwrapped_rows, unwrapped_text, _) = layout(false);
    assert!(wrapped_rows > logical_line_count(&wrapped_text));
    assert_eq!(unwrapped_rows, logical_line_count(&unwrapped_text));
    assert_eq!(wrapped_text, unwrapped_text);
}

#[test]
fn git_marker_lane_has_constant_width_and_spacing_at_every_digit_count() {
    let editor_left = 12.0;
    let git_width = f32::from(crate::git::editor::GUTTER_WIDTH);

    for rendered_number_width in [7.0, 14.0, 21.0, 28.0, 42.0, 84.0] {
        let number_gutter = editor_gutter_width(Some(rendered_number_width), false);
        let combined_gutter = editor_gutter_width(Some(rendered_number_width), true);
        let galley_x = editor_left + f32::from(combined_gutter);
        let number_slot_left =
            editor_gutter_geometry(galley_x).line_number_right - rendered_number_width;

        assert!((number_slot_left - (editor_left + git_width + 8.0)).abs() < 1.0);
        assert_eq!(
            combined_gutter - number_gutter,
            crate::git::editor::GUTTER_WIDTH
        );
    }

    assert_eq!(editor_gutter_width(None, false), 4);
    assert_eq!(editor_gutter_width(None, true), 10);
    assert_eq!(editor_gutter_width(Some(f32::NAN), true), 17);
    assert_eq!(editor_gutter_width(Some(f32::INFINITY), true), 17);
    assert_eq!(editor_gutter_width(Some(f32::MAX), false), 121);
    assert_eq!(editor_gutter_width(Some(f32::MAX), true), 127);
}

#[test]
fn line_number_baselines_follow_source_glyphs_and_keep_a_small_gap() {
    let context = egui::Context::default();
    context
        .run_ui(Default::default(), |ui| {
            for font in [
                egui::FontId::monospace(14.0),
                egui::FontId::proportional(19.0),
            ] {
                let mut job = egui::text::LayoutJob::simple(
                    "αβ mixed\n\nwrapped source text".into(),
                    font.clone(),
                    Color32::WHITE,
                    80.0,
                );
                for section in &mut job.sections {
                    section.format.line_height = Some(32.0);
                }
                let source = ui.fonts_mut(|fonts| fonts.layout_job(job));
                let number =
                    ui.painter()
                        .layout_no_wrap("123".into(), font.clone(), Color32::WHITE);
                let width = line_number_column_width(ui, 123, &font);
                for text in ["1", "88", "100", "123"] {
                    assert!(
                        ui.painter()
                            .layout_no_wrap(text.into(), font.clone(), Color32::WHITE)
                            .size()
                            .x
                            <= width + 0.01
                    );
                }
                let number_baseline = number.rows[0].pos.y + number.rows[0].glyphs[0].pos.y;
                for row in &source.rows {
                    let top = 40.0 + row.pos.y;
                    let gutter = editor_gutter_geometry(200.0);
                    let position =
                        line_number_position(gutter.line_number_right, top, row, &number);
                    assert!((200.0 - position.x - number.size().x - 3.0).abs() < 0.001);
                    if let Some(glyph) = row.glyphs.first() {
                        assert!((position.y + number_baseline - top - glyph.pos.y).abs() < 0.001);
                    } else {
                        assert!(position.y >= top);
                        assert!(position.y + number.size().y <= top + row.size.y + 0.001);
                    }
                }
            }
        })
        .drop_without_applying_deltas();
}

#[test]
fn folding_gutter_toggles_from_number_and_arrow_without_overlapping_git() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let source = "#let f(x) = {\n  αβ\n}\nVisible after fold".to_owned();
    let mut folding = crate::folding::Folding::default();
    folding.prepare(
        DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(1), 0, 0),
        Arc::from(source.as_str()),
        &crate::editor_features::context_regions(
            &typst_syntax::Source::detached(source.clone()),
            &source,
        ),
    );
    let mut harness = Harness::builder()
        .with_size(Vec2::new(500.0, 300.0))
        .build_ui_state(
            |ui, (source, folding): &mut (String, crate::folding::Folding)| {
                let marker = ui.painter().layout_no_wrap(
                    "...".into(),
                    egui::FontId::monospace(14.0),
                    Color32::WHITE,
                );
                let marker_width = marker.size().x + 8.0;
                folding.set_marker_width(marker_width);
                let mut layout = |ui: &egui::Ui, text: &dyn egui::TextBuffer, width: f32| {
                    folding.layout(ui.painter().layout(
                        text.as_str().into(),
                        egui::FontId::monospace(14.0),
                        Color32::WHITE,
                        width,
                    ))
                };
                let mut output = egui::TextEdit::multiline(source)
                    .code_editor()
                    .frame(egui::Frame::new().inner_margin(egui::Margin {
                        left: editor_gutter_width(Some(7.0), true),
                        right: 4,
                        top: 2,
                        bottom: 2,
                    }))
                    .layouter(&mut layout)
                    .show(ui);
                let rows = logical_line_row_ranges(&output.galley.rows);
                paint_line_numbers(ui, &output, &rows, egui::FontId::monospace(14.0));
                let cursors = editor_layout::CursorIndex::new(&output.galley);
                let gutter_clicked = paint_fold_controls(ui, &output, &cursors, folding, true);
                let marker_clicked =
                    paint_fold_markers(ui, &output, &cursors, folding, &marker, marker_width);
                if let Some(region) = gutter_clicked.or(marker_clicked) {
                    output.response.request_focus();
                    folding.toggle(region.line);
                    output
                        .state
                        .cursor
                        .set_char_range(Some(CCursorRange::one(CCursor::new(region.header))));
                    output.state.clone().store(ui.ctx(), output.response.id);
                    ui.ctx().request_repaint();
                }
            },
            (source.clone(), folding),
        );
    harness.run();
    harness.get_by_label("Collapse line 1").click();
    harness.run();
    assert!(harness.state().1.is_collapsed(0));
    assert_eq!(harness.state().0, source);
    let arrow = harness.get_by_label("Expand line 1").rect().left_center() + Vec2::new(2.5, 0.0);
    harness.event(egui::Event::PointerMoved(arrow));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: arrow,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.run();
    assert!(!harness.state().1.is_collapsed(0));
    assert_eq!(harness.state().0, source);
    harness.get_by_label("Collapse line 1").click();
    harness.run();
    harness.get_by_label("Expand folded line 1").click();
    harness.run();
    assert!(!harness.state().1.is_collapsed(0));
    harness.get_by_label("Collapse line 1").click();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.run();
    harness.event(egui::Event::Copy);
    harness.step();
    assert!(
        harness.output().platform_output.commands.iter().any(
            |command| matches!(command, egui::OutputCommand::CopyText(text) if text == &source)
        )
    );
}

#[test]
fn production_theme_preference_releases_system_override_but_keeps_explicit_modes() {
    assert_eq!(
        active_theme_preference(InterfaceTheme::System, false, false),
        egui::ThemePreference::System
    );
    assert_eq!(
        active_theme_preference(InterfaceTheme::System, false, true),
        egui::ThemePreference::System
    );
    assert_eq!(
        active_theme_preference(InterfaceTheme::Light, false, false),
        egui::ThemePreference::Light
    );
    assert_eq!(
        active_theme_preference(InterfaceTheme::Dark, false, true),
        egui::ThemePreference::Dark
    );
    assert_eq!(
        active_theme_preference(InterfaceTheme::System, true, false),
        egui::ThemePreference::Light
    );
    assert_eq!(
        active_theme_preference(InterfaceTheme::System, true, true),
        egui::ThemePreference::Dark
    );

    let context = egui::Context::default();
    context.set_theme(active_theme_preference(
        InterfaceTheme::System,
        false,
        false,
    ));
    let output = context.run_ui(
        egui::RawInput {
            system_theme: Some(egui::Theme::Light),
            ..Default::default()
        },
        |_| {},
    );
    assert!(output.viewport_output.values().any(|viewport| {
        viewport.commands.iter().any(|command| {
            matches!(
                command,
                egui::ViewportCommand::SetTheme(egui::SystemTheme::SystemDefault)
            )
        })
    }));
    output.drop_without_applying_deltas();
    assert_eq!(context.theme(), egui::Theme::Light);

    for system_theme in [egui::Theme::Dark, egui::Theme::Light] {
        context
            .run_ui(
                egui::RawInput {
                    system_theme: Some(system_theme),
                    ..Default::default()
                },
                |_| {},
            )
            .drop_without_applying_deltas();
        assert_eq!(context.theme(), system_theme);
    }

    context.set_theme(active_theme_preference(InterfaceTheme::Light, false, false));
    context
        .run_ui(
            egui::RawInput {
                system_theme: Some(egui::Theme::Dark),
                ..Default::default()
            },
            |_| {},
        )
        .drop_without_applying_deltas();
    assert_eq!(context.theme(), egui::Theme::Light);

    context.set_theme(active_theme_preference(InterfaceTheme::Dark, false, true));
    context
        .run_ui(
            egui::RawInput {
                system_theme: Some(egui::Theme::Light),
                ..Default::default()
            },
            |_| {},
        )
        .drop_without_applying_deltas();
    assert_eq!(context.theme(), egui::Theme::Dark);
}

#[test]
fn system_appearance_changes_select_the_configured_theme_pair_in_both_directions() {
    let mut settings = AppSettings {
        interface_theme: InterfaceTheme::System,
        light_theme: ColorThemeChoice::builtin("paper-light"),
        dark_theme: ColorThemeChoice::builtin("catppuccin-mocha"),
        ..AppSettings::default()
    };
    let light = active_theme_request(&settings, Some(egui::Theme::Light), None);
    let dark = active_theme_request(&settings, Some(egui::Theme::Dark), None);
    let light_again = active_theme_request(&settings, Some(egui::Theme::Light), None);
    assert_eq!(
        light.source,
        ThemeSourceRequest::Builtin("paper-light".to_owned())
    );
    assert_eq!(
        dark.source,
        ThemeSourceRequest::Builtin("catppuccin-mocha".to_owned())
    );
    assert_ne!(light, dark);
    assert_eq!(light, light_again);

    settings.interface_theme = InterfaceTheme::Light;
    let fixed_light = active_theme_request(&settings, Some(egui::Theme::Light), None);
    assert_eq!(
        fixed_light,
        active_theme_request(&settings, Some(egui::Theme::Dark), None)
    );
    assert_eq!(fixed_light.source, light.source);

    settings.interface_theme = InterfaceTheme::Dark;
    let fixed_dark = active_theme_request(&settings, Some(egui::Theme::Dark), None);
    assert_eq!(
        fixed_dark,
        active_theme_request(&settings, Some(egui::Theme::Light), None)
    );
    assert_eq!(fixed_dark.source, dark.source);
}

#[test]
fn theme_resolution_uses_the_slot_for_effective_appearance() {
    let mut settings = AppSettings {
        light_theme: ColorThemeChoice::builtin("paper-light"),
        dark_theme: ColorThemeChoice::sublime("/themes/custom.sublime-color-scheme"),
        theme_invert: true,
        theme_hue_shift_degrees: -20,
        ..AppSettings::default()
    };
    let override_profile = CaptureThemeProfile {
        name: "catppuccin-mocha".to_owned(),
        invert: false,
        hue_shift_degrees: 45,
    };

    let launch = active_theme_request(&settings, Some(egui::Theme::Light), Some(&override_profile));
    assert_eq!(
        launch.source,
        ThemeSourceRequest::Builtin("catppuccin-mocha".to_owned())
    );
    assert!(!launch.invert);
    assert_eq!(launch.hue_shift_degrees, 45);

    let imported = active_theme_request(&settings, Some(egui::Theme::Dark), None);
    assert_eq!(
        imported.source,
        ThemeSourceRequest::Sublime(PathBuf::from("/themes/custom.sublime-color-scheme"))
    );
    assert!(imported.invert);
    assert_eq!(imported.hue_shift_degrees, -20);

    let builtin = active_theme_request(&settings, Some(egui::Theme::Light), None);
    assert_eq!(
        builtin.source,
        ThemeSourceRequest::Builtin("paper-light".to_owned())
    );

    settings.interface_theme = InterfaceTheme::Light;
    let explicit_light = active_theme_request(&settings, Some(egui::Theme::Dark), None);
    assert_eq!(explicit_light.source, builtin.source);

    settings.interface_theme = InterfaceTheme::Dark;
    let explicit_dark = active_theme_request(&settings, Some(egui::Theme::Light), None);
    assert_eq!(explicit_dark.source, imported.source);
}

#[test]
fn system_theme_selects_a_light_or_dark_tiptop_palette() {
    let settings = AppSettings::default();
    let light = active_theme_request(&settings, Some(egui::Theme::Light), None);
    let dark = active_theme_request(&settings, Some(egui::Theme::Dark), None);
    assert_eq!(
        light.source,
        ThemeSourceRequest::Builtin("tiptop-light".to_owned())
    );
    assert_eq!(
        dark.source,
        ThemeSourceRequest::Builtin("tiptop-dark".to_owned())
    );
}

#[test]
fn only_backend_or_tool_changes_restart_tinymist() {
    assert!(!tinymist_restart_required(false, false, false));
    assert!(tinymist_restart_required(true, false, false));
    assert!(tinymist_restart_required(false, true, false));
    assert!(tinymist_restart_required(false, false, true));
}

#[test]
fn sublime_theme_accepts_either_slot_before_color_transforms() {
    let temp = tempfile::tempdir().expect("create temporary theme directory");
    let path = temp.path().join("Dark.sublime-color-scheme");
    fs::write(
        &path,
        r##"{
            "name": "Test Dark",
            "globals": {
                "background": "#151820",
                "foreground": "#edf1f7"
            }
        }"##,
    )
    .expect("write dark Sublime theme");

    let mismatched = ActiveThemeRequest {
        source: ThemeSourceRequest::Sublime(path.clone()),
        invert: true,
        hue_shift_degrees: 30,
        colors: Default::default(),
        fallback_dark: false,
    };
    let opposite = load_active_theme(&mismatched).expect("light slot accepts a dark file");

    let matching = ActiveThemeRequest {
        fallback_dark: true,
        ..mismatched
    };
    let transformed = load_active_theme(&matching).expect("dark slot accepts the dark file");
    assert!(!transformed.dark_mode, "inversion runs after loading");
    assert_eq!(opposite.palette, transformed.palette);
}

#[test]
fn active_theme_transform_is_ordered_and_non_cumulative() {
    let request = ActiveThemeRequest {
        source: ThemeSourceRequest::Builtin("catppuccin-latte".to_owned()),
        invert: true,
        hue_shift_degrees: 30,
        colors: crate::theme_transform::ThemeColorAdjustments {
            luminosity: 15,
            brightness: -5,
            contrast: 110,
            saturation: 90,
        },
        fallback_dark: false,
    };
    let original = builtin_themes::find("catppuccin-latte").unwrap();
    let expected = request.transform().apply_rgba(original.palette.background);
    let first = load_active_theme(&request).unwrap();
    let second = load_active_theme(&request).unwrap();

    assert_eq!(first.palette.background, expected);
    assert_eq!(first.palette, second.palette);
    assert_eq!(first.syntect_theme, second.syntect_theme);
    assert!(first.dark_mode);
}

#[test]
fn unknown_themes_report_an_error_and_use_the_paired_fallback() {
    let request = ActiveThemeRequest {
        source: ThemeSourceRequest::Builtin("does-not-exist".to_owned()),
        invert: false,
        hue_shift_degrees: 0,
        colors: Default::default(),
        fallback_dark: true,
    };
    let (fallback, error) = load_active_theme_or_fallback(&request);
    assert!(error.unwrap().contains("does-not-exist"));
    assert_eq!(fallback.name.as_deref(), Some("Tiptop Dark"));
    assert!(fallback.dark_mode);
}

#[test]
fn light_and_dark_styles_have_identical_layout_geometry() {
    let context = egui::Context::default();
    theme::configure_styles(&context);
    let dark = context.style_of(egui::Theme::Dark);
    let light = context.style_of(egui::Theme::Light);

    assert_eq!(dark.spacing, light.spacing);
    assert_eq!(dark.text_styles, light.text_styles);
    assert_eq!(dark.spacing.item_spacing, egui::vec2(6.0, 4.0));
    assert_eq!(dark.spacing.button_padding, egui::vec2(7.0, 3.0));
    assert_eq!(
        dark.text_styles.get(&egui::TextStyle::Monospace),
        Some(&theme::editor_font())
    );
}

#[test]
fn bottom_status_collects_every_non_preview_fallback() {
    let settings = AppSettings::default();
    let typst = ToolResolution {
        bundled_program: None,
        command: Default::default(),
        kind: ToolKind::Typst,
        program: PathBuf::from("typst"),
        origin: ToolOrigin::Path,
        fallback_reason: Some("bundled Typst is missing; using PATH".to_owned()),
    };
    let tinymist = ToolResolution {
        bundled_program: None,
        command: Default::default(),
        kind: ToolKind::Tinymist,
        program: PathBuf::from("tinymist"),
        origin: ToolOrigin::Missing,
        fallback_reason: Some("Tinymist is unavailable".to_owned()),
    };

    let details = non_preview_fallback_details_for(&settings, None, &typst, &tinymist);
    assert_eq!(details.len(), 3);
    assert!(details[0].starts_with("Appearance:"));
    assert_eq!(details[1], "Typst: bundled Typst is missing; using PATH");
    assert_eq!(details[2], "Tinymist: Tinymist is unavailable");
}

#[test]
fn git_line_change_summary_keeps_all_change_categories_visible() {
    let context = egui::Context::default();
    let summary = EditorApp::git_line_change_summary(
        &context,
        crate::git::repository::diff::LineChangeCounts {
            added: 12,
            modified: 3,
            deleted: 7,
        },
    );

    assert_eq!(summary.text, "Git: +12 · ~3 · -7");
    for (section, kind) in [1, 3, 5].into_iter().zip([
        crate::git::repository::diff::ChangeKind::Added,
        crate::git::repository::diff::ChangeKind::Modified,
        crate::git::repository::diff::ChangeKind::Deleted,
    ]) {
        assert_eq!(summary.sections[section].format.color, kind.color(&context));
    }
}

#[test]
fn locked_source_commands_preserve_selection_history_and_clipboard_requests() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    let original = "#table(columns: 2, [A], [B], [C], [D])";
    app.document_mut().replace_unprojected_untitled(original);
    app.document_mut().edit(CCursorRange::default(), |source| {
        source.push_str("\nA draft.")
    });
    let table = editable_table_at(app.document().source(), 2).unwrap();
    app.begin_table_editor(table);
    assert!(app.table_editor.is_some());
    let key = app.document().key();
    let before = app.document().source().clone();
    let selection = CCursorRange::two(CCursor::new(8), CCursor::new(2));
    app.store_editor_cursor(&context, selection);
    let source_id = source_editor_id(&context);
    context.memory_mut(|memory| memory.request_focus(source_id));

    for command in [
        AppCommand::Undo,
        AppCommand::Redo,
        AppCommand::Cut,
        AppCommand::Paste,
        AppCommand::ToggleComment,
        AppCommand::Format,
        AppCommand::NewTable,
        AppCommand::EditTable,
        AppCommand::ImportCitation,
    ] {
        app.execute_app_command(command, &context, None);
        assert_eq!(app.document().key(), key, "{command:?}");
        assert_eq!(app.document().source(), &before, "{command:?}");
        assert_eq!(
            app.editor_snapshot(&context).cursor,
            selection,
            "{command:?}"
        );
        assert!(app.pending_widget_paste.is_none(), "{command:?}");
        assert!(app.table_editor.is_some(), "{command:?}");
        assert_eq!(
            context.memory(|memory| memory.focused()),
            Some(source_editor_id(&context))
        );
    }

    // Direct keyboard/context helpers have the same admission rule as the menu.
    app.undo_editor(&context, false);
    app.cut_editor_selection(&context);
    app.request_editor_paste(&context);
    app.toggle_comments(&context);
    app.apply_editor_completion(0, &context);
    assert!(!app.set_tex_mode(true, &context));
    assert_eq!(app.document().key(), key);
    assert_eq!(app.document().source(), &before);
    assert_eq!(app.editor_snapshot(&context).cursor, selection);
    assert!(app.pending_widget_paste.is_none());
    assert!(app.document().config().is_none());

    assert!(!source_mutating_command(AppCommand::ComfyPreview));

    // Rejecting an edit must not consume the real document's undo history.
    app.table_editor = None;
    app.undo_editor(&context, false);
    assert_eq!(app.document().source(), original);
}

#[test]
fn tex_completion_is_local_and_applies_one_safe_edit() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.document_mut().edit(CCursorRange::default(), |source| {
        *source = "#mi(`\\alp`)".into()
    });
    app.request_editor_completion(9, Rect::ZERO, true);
    let completion = app.editor_completion.as_ref().unwrap();
    assert!(completion.provenance.is_local());
    let index = completion
        .items
        .iter()
        .position(|item| item.label == "\\alpha")
        .unwrap();
    app.apply_editor_completion(index, &context);
    assert_eq!(app.document().source(), "#mi(`\\alpha`)");
    assert!(completion_requested_after_events(&[egui::Event::Text(
        "\\".into()
    )]));
}

const PROJECTED_SOURCE: &str = "#import \"@preview/mitex:0.2.7\": mi\n文 #mi(`\\alpha+😀`) tail\n";

#[test]
fn compile_toolbar_names_the_selected_engine_in_every_button_style() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    for style in crate::settings::ToolbarStyle::ALL {
        for engine in crate::tex::settings::BuildEngine::ALL {
            let directory = tempfile::tempdir().unwrap();
            let context = egui::Context::default();
            let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
            app.document_mut().replace_untitled_kind(DocumentKind::Tex);
            app.settings.tex.build_engine = engine;
            app.settings.toolbar_style = style;
            let mut harness = Harness::builder()
                .with_size(Vec2::new(1600.0, 80.0))
                .build_ui_state(|ui, app: &mut EditorApp| app.show_toolbar(ui, None), app);
            harness.run_steps(3);
            assert!(harness.get_by_label(engine.label()).rect().width() > 40.0);
        }
    }
}

#[test]
fn projected_application_toolbar_toggle_is_local_to_document() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.document_mut().replace_unprojected_untitled("");
    let mut harness = Harness::builder()
        .with_size(Vec2::new(1200.0, 80.0))
        .build_ui_state(
            |ui, app: &mut EditorApp| app.show_toolbar(ui, Some(&eframe::Frame::_new_kittest())),
            app,
        );
    harness.run_steps(3);
    harness.get_by_label("auto-miTeX").click();
    harness.run_steps(3);
    assert!(harness.state().document().config().is_some());
    assert!(harness.state().pending_settings.is_none());
    assert!(!harness.state().settings.mitex_auto_enable);
    harness.get_by_label("auto-miTeX").click();
    harness.run_steps(3);
    assert!(harness.state().document().config().is_none());
    assert!(harness.state().pending_settings.is_none());
}

#[test]
fn projected_application_toolbar_order_and_right_alignment_survive_resizing() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    for width in [680.0, 900.0, 1200.0] {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
        app.document_mut().replace_unprojected_untitled("");
        app.settings.titlebar_menus = true;
        let mut harness = Harness::builder()
            .with_size(Vec2::new(width, 80.0))
            .build_ui_state(
                |ui, app: &mut EditorApp| {
                    app.show_toolbar(ui, Some(&eframe::Frame::_new_kittest()))
                },
                app,
            );
        harness.run_steps(3);
        // The untitled Typst entry uses Tinymist where an interactive preview
        // exists, and the Typst CLI binary elsewhere.
        let interactive_platform = cfg!(any(target_os = "macos", target_os = "windows"));
        let mut labels = vec![
            "Window color",
            "File",
            "Edit",
            "View",
            "Untitled.typ",
            "Preview controls",
            "auto-miTeX",
            "Find",
        ];
        if !interactive_platform {
            labels.push("Pause");
        }
        labels.push(if interactive_platform {
            "Tinymist"
        } else {
            "Typst"
        });
        if interactive_platform {
            labels.push("PDF");
        }
        labels.extend(["Settings", "Layout"]);
        let mut previous_right = 0.0;
        for label in labels {
            let rect = harness.get_by_label(label).rect();
            assert!(
                rect.left() >= previous_right,
                "{width}: {label} overlaps preceding control: {rect:?}, previous right {previous_right}"
            );
            assert!(rect.right() <= width, "{width}: {label} clips");
            previous_right = rect.right();
        }
        assert!(
            width - previous_right <= 12.0,
            "controls must hug the right edge"
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn toolbar_reserves_native_controls_without_a_frame_at_every_ui_scale() {
    for zoom in [0.75, 1.0, 1.5] {
        let context = egui::Context::default();
        context.set_zoom_factor(zoom);
        context
            .run_ui(Default::default(), |ui| {
                ui.horizontal(|ui| {
                    let start = ui.cursor().left();
                    theme::reserve_window_controls(ui);
                    let reserved = ui.cursor().left() - start;
                    assert!(
                        (reserved * ui.ctx().zoom_factor() - 80.0).abs() <= 1.0,
                        "native inset at zoom {zoom}: {reserved} egui points"
                    );
                });
            })
            .drop_without_applying_deltas();
    }
}

#[test]
fn malformed_source_links_do_not_guess_a_cursor_position() {
    for suffix in [
        "?line=oops#L2",
        "?line=2&column=oops",
        "?line=0",
        "#L2:0",
        "#L2:bad",
        "#L2:3:4",
    ] {
        let url = url::Url::parse(&format!("file:///tmp/main.typ{suffix}")).unwrap();
        assert_eq!(source_position_from_url(&url), None, "{suffix}");
    }
    for suffix in ["?line=2", "#L2"] {
        let url = url::Url::parse(&format!("file:///tmp/main.typ{suffix}")).unwrap();
        assert_eq!(source_position_from_url(&url), Some((2, 1)));
    }
}

#[test]
fn projected_application_toolbar_hides_incompatible_documents_but_keeps_active_toggle() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    for source in ["$ native $", "#let mi(x) = x", "#let unfinished = ("] {
        app.document_mut().replace_unprojected_untitled(source);
        assert!(!app.tex_mode_available(), "{source}");
    }
    app.document_mut().replace_unprojected_untitled("");
    assert!(app.tex_mode_available());
    assert!(app.set_tex_mode(true, &context));
    app.document_mut().edit(CCursorRange::default(), |source| {
        source.push_str("$unfinished")
    });
    assert!(
        app.tex_mode_available(),
        "active mode must remain visible during incomplete edits"
    );
    app.document_mut().replace_loaded_unprojected(
        "text".into(),
        directory.path().join("notes.txt"),
        DocumentKind::Text,
        None,
    );
    assert!(!app.tex_mode_available());
}

#[test]
fn projected_application_capture_fixture_is_clean_repeatable_and_restorable() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    let original = app.document().source().clone();
    app.snapshot_scene = Some(UiSnapshotScene::MitexDollars);
    let mut qa = QaSession::default();
    qa.prepare(&mut app, &context);
    assert!(app.document().config().is_some());
    assert!(
        !app.document().is_dirty(),
        "screenshot-exit must not require an unsaved-file decision"
    );
    let key = app.document().key();
    qa.prepare(&mut app, &context);
    assert_eq!(app.document().key(), key);
    // Switching scenes must not try interpreting native fixture math as TeX.
    let mut fixture = DocumentSession::new(
        tiptoptyp_core::document::WindowSessionId::new(2),
        &original,
        DocumentKind::Typst,
    );
    fixture.replace_unprojected_untitled("$native$");
    SceneDocument::capture(&fixture).restore(app.document_mut());
    assert!(app.document().config().is_none());
    assert_eq!(app.document().source(), "$native$");
}

#[test]
fn projected_application_untitled_compile_uses_real_source_directory_in_both_modes() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.document_mut().replace_unprojected_untitled("");
    let root = directory.path().canonicalize().unwrap();
    assert_eq!(app.preview_source_directory(), root);
    assert!(app.set_tex_mode(true, &context));
    assert_eq!(app.preview_source_directory(), root);
    assert!(!app.preview_document_path().parent().unwrap().exists());
}

#[test]
fn projected_application_settings_toggle_local_completion_and_block_save() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.document_mut().replace_unprojected_untitled("");
    let mut settings = app.settings.clone();
    settings.mitex_auto_enable = true;
    app.apply_shared_settings(settings, &context);
    assert!(app.document().config().is_some());
    app.document_mut().edit(CCursorRange::default(), |source| {
        *source = "$ x $".into();
    });
    app.request_editor_completion(3, Rect::ZERO, true);
    assert!(
        app.editor_completion.is_none(),
        "plain TeX math has no visible completion state and suppresses Typst completions"
    );
    assert!(
        app.activity.completion.is_none(),
        "no server request for a local-owned region"
    );
    app.document_mut().edit(CCursorRange::default(), |source| {
        *source = "$\\alp$\n$\n  \\beta\n$".into()
    });
    app.request_editor_completion(5, Rect::ZERO, true);
    let completion = app.editor_completion.as_ref().unwrap();
    assert!(completion.provenance.is_local());
    let index = completion
        .items
        .iter()
        .position(|item| item.label == "\\alpha")
        .unwrap();
    app.apply_editor_completion(index, &context);
    assert_eq!(app.document().source(), "$\\alpha$\n$\n  \\beta\n$");
    let canonical = app.canonical_document_source().unwrap();
    assert!(canonical.contains("#mi(\"\\\\alpha\")"));
    assert!(canonical.contains("#mitex(\"\n  \\\\beta\n\")"));
    let mut settings = app.settings.clone();
    settings.mitex_auto_enable = false;
    app.apply_shared_settings(settings, &context);
    assert!(
        app.document().config().is_some(),
        "changing the preference must not disable an active document"
    );
    assert!(app.set_tex_mode(false, &context));
    assert!(app.document().config().is_none());
    assert_eq!(app.document().source(), &canonical);
    app.document_mut()
        .replace_unprojected_untitled("$ native math $");
    assert!(!app.set_tex_mode(true, &context));
    assert!(
        app.notice
            .as_ref()
            .unwrap()
            .message
            .contains("native Typst math on line 1")
    );
    assert!(app.document().config().is_none());
}

#[test]
fn projected_application_index_and_file_link_navigation_use_canonical_lines() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.document_mut().replace_unprojected_untitled("");
    assert!(app.set_tex_mode(true, &context));
    app.document_mut().edit(CCursorRange::default(), |source| {
        *source = "$x$\n= Target\n".into()
    });
    let path = directory.path().join("main.typ");
    fs::write(&path, "").unwrap();
    let path = path.canonicalize().unwrap();
    let overrides = BTreeMap::from([(path.clone(), app.canonical_document_source().unwrap())]);
    let index = analyze_project(directory.path(), &path, &overrides);
    let target = &index.outline[0];
    assert_eq!(target.line, 3);
    app.apply_file_link_location(None, Some((target.line, 1)));
    assert_eq!(
        app.pending_editor_selection,
        Some(EditorSelection::Focus(4..4))
    );
    app.apply_editor_location(None, Some((2, 1)));
    assert_eq!(
        app.pending_editor_selection,
        Some(EditorSelection::Focus(4..4)),
        "diagnostics are already mapped"
    );
}

#[test]
#[ignore = "requires installed Typst, Tinymist and the pinned MiTeX package"]
fn projected_application_compiles_real_inline_and_block_output() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.document_mut().replace_unprojected_untitled("");
    assert!(app.set_tex_mode(true, &context));
    app.document_mut().edit(CCursorRange::default(), |source| {
        *source = "Inline $\\alpha+\\beta$.\n$\n  \\sum_{n=1}^{\\infty} \\frac{1}{n^2}=\\frac{\\pi^2}{6}\n$\n".into();
    });
    let path = directory.path().join("main.typ");
    let request = app
        .document()
        .prepare_save(path.clone(), DocumentKind::Typst)
        .unwrap();
    let canonical = request.source().to_owned();
    fs::write(&path, &canonical).unwrap();
    app.document_mut()
        .record_save(request.committed(fingerprint(canonical.as_bytes())))
        .unwrap();
    let tool =
        crate::toolchain::resolve_tool(crate::toolchain::ToolKind::Typst, &app.settings.typst);
    let output = std::process::Command::new(tool.program)
        .arg("compile")
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        fs::read(path.with_extension("pdf"))
            .unwrap()
            .starts_with(b"%PDF")
    );
    app.document_mut()
        .replace_loaded(
            fs::read_to_string(&path).unwrap(),
            path,
            DocumentKind::Typst,
            None,
        )
        .unwrap();
    assert!(app.document().source().contains("$\\alpha+\\beta$"));
    assert!(app.document().source().contains("$\n  \\sum"));
    assert_eq!(app.canonical_document_source().unwrap(), canonical);
    let program = crate::toolchain::resolve_tool(
        crate::toolchain::ToolKind::Tinymist,
        &app.settings.tinymist,
    )
    .program;
    let path = app.document().path().as_ref().unwrap();
    let generation = app
        .tinymist
        .start_workspace(
            TinymistConfig::new(directory.path())
                .with_entry_path(path)
                .with_executable(program),
        )
        .unwrap();
    app.tinymist
        .did_open(
            generation,
            TextDocument::from_path(path, 1, &canonical).unwrap(),
            Vec::new(),
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut success = false;
    while Instant::now() < deadline && !success {
        while let Some(event) = app.tinymist.try_recv() {
            match event {
                TinymistEvent::CompileStatus {
                    status: crate::tinymist::CompileStatus::CompileSuccess,
                    ..
                } => success = true,
                TinymistEvent::CompileStatus {
                    status: crate::tinymist::CompileStatus::CompileError,
                    ..
                } => panic!("Tinymist rejected generated MiTeX"),
                TinymistEvent::Error {
                    fatal: true,
                    message,
                    ..
                } => panic!("{message}"),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    app.tinymist.stop_workspace(generation).unwrap();
    assert!(
        success,
        "Tinymist did not compile the generated inline/display MiTeX"
    );
}

fn projected_test_app(context: &egui::Context, directory: &Path) -> EditorApp {
    let mut app = EditorApp::dormant_for_tests(context, directory.to_owned());
    app.snapshot_scene = None;
    app.document_mut()
        .replace_unprojected_untitled(PROJECTED_SOURCE);
    app.document_mut()
        .enable(tiptoptyp::mitex_projection::Config::default())
        .unwrap();
    app
}

#[test]
fn projected_application_save_autosave_and_backing_source_use_canonical_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = projected_test_app(&context, directory.path());
    app.document_mut().edit(CCursorRange::default(), |source| {
        source.push_str("New $\\beta$")
    });
    let displayed = app.document().source().clone();
    let canonical = app.canonical_document_source().unwrap();
    assert!(displayed.contains("$\\alpha+😀$"));
    assert!(canonical.contains("#mi(`\\alpha+😀`)"));
    assert!(canonical.contains("#mi(\"\\\\beta\")"));
    assert_eq!(app.preview_document_source().unwrap().as_ref(), canonical);
    let path = directory.path().join("saved.typ");
    assert!(app.save_to(path.clone(), &context));
    app.finish_save_for_test(&context);
    assert_eq!(fs::read_to_string(&path).unwrap(), canonical);
    assert_eq!(app.document().source(), &displayed);
    assert_eq!(
        app.document().disk_fingerprint(),
        Some(fingerprint(canonical.as_bytes()))
    );
    assert!(!app.is_dirty());
    app.tinymist_sync.active_backing = Some(
        UnsavedTextDocument::create(
            directory.path(),
            directory.path(),
            "Unsaved.typ",
            "placeholder",
        )
        .unwrap(),
    );
    let backing = app.tinymist_sync.active_backing.as_ref().unwrap();
    let backing_path = backing.path().to_owned();
    #[cfg(unix)]
    {
        // Exercise the app adapter, projection and ordered IO worker together.
        // The fixture is a local LSP stand-in, not an installed Tinymist binary.
        let (config, _, formatted) =
            crate::tinymist::backing_tests::server(directory.path(), &backing_path);
        let generation = app.tinymist.start_workspace(config).unwrap();
        let version = revision_as_i32(app.document().revision());
        assert!(version > 0);
        let uri = backing.uri().to_owned();
        app.tinymist
            .did_open(
                generation,
                backing.text_document(version - 1, "placeholder"),
                Vec::new(),
            )
            .unwrap();
        crate::tinymist::backing_tests::await_event(&app.tinymist, |event| {
            matches!(event, TinymistEvent::Initialized { .. })
        });
        app.tinymist_sync
            .fixture_session(generation, Some(uri.clone()), None);
        app.tinymist_sync
            .confirm_open(app.tinymist_sync.current_uri().unwrap().to_owned().as_str());
        app.sync_tinymist_change().unwrap();
        app.tinymist
            .format_document(generation, &uri, version, 17)
            .unwrap();
        // The extra notification lets the stand-in's line reader finish the
        // formatting frame. It copies the real backing bytes at that barrier.
        app.tinymist
            .set_preview_refresh(generation, crate::tinymist::PreviewRefresh::OnSave)
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while fs::read_to_string(&formatted).ok().as_deref() != Some(canonical.as_str()) {
            assert!(
                Instant::now() < deadline,
                "formatting did not observe projected canonical bytes"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(fs::read_to_string(&backing_path).unwrap(), canonical);
    }
    #[cfg(not(unix))]
    app.sync_tinymist_change().unwrap();
    // Without a live backing consumer there is deliberately no disk update.
    // Keep the general save/projection assertions on platforms without /bin/sh.
    let expected_backing = if cfg!(unix) {
        canonical.as_str()
    } else {
        "placeholder"
    };
    assert_eq!(fs::read_to_string(&backing_path).unwrap(), expected_backing);
    app.document_mut().edit(CCursorRange::default(), |source| {
        source.push_str("$unfinished")
    });
    assert!(app.is_dirty());
    app.settings.auto_save = true;
    app.schedule_autosave_if_needed();
    assert!(app.active_autosave_deadline().is_some());
    assert!(!app.save_to_with_intent(path.clone(), SaveIntent::Auto, &context));
    assert!(app.sync_tinymist_change().is_err());
    assert!(app.preview_document_source().is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), canonical);
    assert_eq!(fs::read_to_string(&backing_path).unwrap(), expected_backing);
    assert!(app.document().source().ends_with("$unfinished"));
    app.document_mut()
        .history_step(false, CCursorRange::default())
        .unwrap();
    assert!(!app.is_dirty());
    app.document_mut()
        .edit(CCursorRange::default(), |source| source.push('!'));
    assert!(app.save_to_with_intent(path.clone(), SaveIntent::Auto, &context));
    app.finish_save_for_test(&context);
    assert_eq!(fs::read_to_string(&path).unwrap(), format!("{canonical}!"));
    app.tinymist_sync.fixture_stop_session();
    app.sync_tinymist_change().unwrap();
    assert_eq!(
        fs::read_to_string(&backing_path).unwrap(),
        expected_backing,
        "a retained mirror without a live consumer is not rewritten"
    );
}

#[test]
fn projected_application_auto_enable_skips_incompatible_files_and_respects_manual_mode() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = projected_test_app(&context, directory.path());
    app.settings.mitex_auto_enable = true;
    let native = directory.path().join("native.typ");
    let compatible = directory.path().join("compatible.typ");
    fs::write(&native, "$native$").unwrap();
    fs::write(&compatible, PROJECTED_SOURCE).unwrap();
    assert!(app.load_path(native));
    assert_eq!(app.document().source(), "$native$");
    assert!(app.document().config().is_none());
    assert!(!app.tex_mode_available());
    assert!(matches!(
        app.notice.as_ref().unwrap().kind,
        NoticeKind::Success
    ));
    assert!(app.load_path(compatible.clone()));
    assert!(app.document().config().is_some());
    assert!(app.set_tex_mode(false, &context));
    assert!(app.settings.mitex_auto_enable);
    let unchanged = app.settings.clone();
    app.apply_shared_settings(unchanged, &context);
    assert!(
        app.document().config().is_none(),
        "manual off survives unrelated settings broadcasts"
    );
    app.settings.mitex_auto_enable = false;
    assert!(app.load_path(compatible));
    assert!(app.document().config().is_none());
    assert!(app.tex_mode_available());
}

#[test]
fn projected_application_refused_save_cancels_close_without_creating_a_file() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = projected_test_app(&context, directory.path());
    app.document_mut()
        .edit(CCursorRange::default(), |source| source.push('$'));
    app.document_workflow
        .continue_after_save(PendingDocumentAction {
            action: DeferredDocumentAction::CloseWindow,
            key: app.document().key(),
            allow_discard: false,
            description: "closing".into(),
        });
    let path = directory.path().join("refused.typ");
    assert!(!app.save_to(path.clone(), &context));
    assert!(!path.exists());
    assert!(!app.document_workflow.has_continuation());
    assert!(app.is_dirty());
    assert!(app.document().source().ends_with('$'));
}

#[test]
fn projected_application_remote_completion_uses_canonical_payload_and_one_undo_step() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = projected_test_app(&context, directory.path());
    let before = app.document().source().clone();
    let editor_cursor = before[..before.find("tail").unwrap()].chars().count() + 4;
    let source_cursor = PROJECTED_SOURCE[..PROJECTED_SOURCE.find("tail").unwrap()]
        .chars()
        .count()
        + 4;
    let position = |cursor| lsp_position_at_scalar(PROJECTED_SOURCE, ScalarOffset::new(cursor));
    app.tinymist_sync
        .fixture_session(Generation(92), Some("file:///completion.typ".into()), None);
    let item = CompletionItem {
        origin: crate::lsp::protocol::CompletionOrigin::LanguageServer,
        label: "longer tail".into(),
        detail: None,
        documentation: None,
        insert_text: "longer tail".into(),
        insert_text_is_snippet: false,
        text_edit: Some(LspTextEdit {
            range: LspRange {
                start: position(source_cursor - 4),
                end: position(source_cursor),
            },
            new_text: "longer tail".into(),
        }),
        additional_text_edits: Vec::new(),
        sort_text: None,
        filter_text: None,
    };
    app.editor_completion = Some(EditorCompletionState {
        key: app.document().key(),
        provenance: CompletionProvenance::Server {
            generation: Generation(92),
            uri: "file:///completion.typ".into(),
            request_token: 1,
        },
        version: revision_as_i32(app.document().revision()),
        cursor: editor_cursor,
        source_cursor,
        anchor: Rect::ZERO,
        explicit: true,
        is_incomplete: false,
        selected: 0,
        items: vec![item.clone()],
        all_items: vec![item],
        source: PROJECTED_SOURCE.into(),
    });
    app.apply_editor_completion(0, &context);
    assert_eq!(
        app.document().source(),
        &before.replace("tail", "longer tail")
    );
    assert_eq!(
        app.pending_editor_selection,
        Some(EditorSelection::Focus(editor_cursor + 7..editor_cursor + 7))
    );
    assert_eq!(
        app.canonical_document_source().unwrap(),
        PROJECTED_SOURCE.replace("tail", "longer tail")
    );
    app.document_mut()
        .history_step(false, CCursorRange::default())
        .unwrap();
    assert_eq!(app.document().source(), &before);
}

#[test]
fn projected_application_formatting_maps_source_and_cursor_then_undoes_one_edit() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = projected_test_app(&context, directory.path());
    app.tinymist_sync
        .fixture_session(Generation(91), Some("file:///format.typ".into()), None);
    let before = app.document().source().clone();
    let cursor = before.chars().count();
    app.store_editor_cursor(&context, CCursorRange::one(CCursor::new(cursor)));
    app.document_mut().set_history_reset(false);
    let start = PROJECTED_SOURCE[..PROJECTED_SOURCE.find("tail").unwrap()]
        .chars()
        .count();
    let edit = LspTextEdit {
        range: LspRange {
            start: lsp_position_at_scalar(PROJECTED_SOURCE, ScalarOffset::new(start)),
            end: lsp_position_at_scalar(PROJECTED_SOURCE, ScalarOffset::new(start + 4)),
        },
        new_text: "longer tail".into(),
    };
    app.formatting
        .request(app.document().key(), formatting::Intent::Edit);
    app.receive_formatted_document(
        &context,
        Generation(91),
        "file:///format.typ",
        revision_as_i32(app.document().revision()),
        app.formatting.request_token().unwrap_or(0),
        vec![edit.clone()],
    );
    assert_eq!(
        app.document().source(),
        &before.replace("tail", "longer tail")
    );
    assert_eq!(
        app.canonical_document_source().unwrap(),
        PROJECTED_SOURCE.replace("tail", "longer tail")
    );
    assert_eq!(
        app.editor_snapshot(&context).cursor.primary.index.0,
        cursor + 7
    );
    app.document_mut()
        .history_step(false, CCursorRange::default())
        .unwrap();
    assert_eq!(app.document().source(), &before);
    assert!(!app.is_dirty());
    let key = app.document().key();
    app.formatting.request(key, formatting::Intent::Edit);
    app.receive_formatted_document(
        &context,
        Generation(91),
        "file:///format.typ",
        revision_as_i32(key.revision - 1),
        app.formatting.request_token().unwrap_or(0),
        vec![edit.clone()],
    );
    assert_eq!(app.document().key(), key);

    app.formatting.request(
        DocumentKey {
            epoch: key.epoch.wrapping_add(1),
            ..key
        },
        formatting::Intent::Edit,
    );
    app.receive_formatted_document(
        &context,
        Generation(91),
        "file:///format.typ",
        revision_as_i32(key.revision),
        app.formatting.request_token().unwrap_or(0),
        vec![edit],
    );
    assert_eq!(app.document().key(), key);
}

#[test]
fn projected_application_diagnostics_and_preview_selection_map_canonical_unicode_positions() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = projected_test_app(&context, directory.path());
    let uri = "file:///diagnostics.typ";
    app.tinymist_sync
        .fixture_session(Generation(0), Some(uri.into()), Some(uri.into()));
    let canonical_cursor = PROJECTED_SOURCE[..PROJECTED_SOURCE.find("tail").unwrap()]
        .chars()
        .count();
    let position = lsp_position_at_scalar(PROJECTED_SOURCE, ScalarOffset::new(canonical_cursor));
    let range = LspRange {
        start: position,
        end: position,
    };
    let diagnostic = LspDiagnostic {
        range,
        severity: Some(LspDiagnosticSeverity::Warning),
        code: None,
        source: None,
        message: "test warning".into(),
        raw: serde_json::json!({}),
    };
    app.receive_editor_diagnostics(
        uri,
        Some(revision_as_i32(app.document().revision())),
        vec![diagnostic.clone()],
    );
    let cursor = app.document().source()[..app.document().source().find("tail").unwrap()]
        .chars()
        .count();
    let (line, column) = line_column_at_char(app.document().source(), cursor);
    let location = app.preview.editor_diagnostics[0].location.unwrap();
    assert_eq!((location.line, location.column), (line, column));
    let name = app
        .preview_document_path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let (canonical_line, canonical_column) =
        line_column_at_char(PROJECTED_SOURCE, canonical_cursor);
    app.set_diagnostics(DiagnosticReport {
        raw: format!("{name}:{canonical_line}:{canonical_column}: warning: CLI test"),
        diagnostics: vec![Diagnostic {
            correction: None,
            provider: None,
            severity: DiagnosticSeverity::Warning,
            source: DiagnosticSource::Main,
            location: Some(crate::diagnostics::DiagnosticLocation {
                line: canonical_line,
                column: canonical_column,
            }),
            message: "CLI test".to_owned(),
            details: Vec::new(),
        }],
    });
    let cli_location = app.preview.diagnostics[0].location.unwrap();
    assert_eq!((cli_location.line, cli_location.column), (line, column));
    app.apply_tinymist_selection(Some(&range));
    assert_eq!(
        app.pending_editor_selection,
        Some(EditorSelection::Focus(cursor..cursor))
    );
    app.document_mut()
        .edit(CCursorRange::default(), |source| source.push('!'));
    let last_published = app.preview.editor_diagnostics.clone();
    app.mark_edited();
    assert_eq!(app.preview.editor_diagnostics, last_published);
    app.receive_editor_diagnostics(uri, None, vec![diagnostic]);
    assert_eq!(
        app.preview.editor_diagnostics, last_published,
        "reject unsafe unversioned replacements while keeping the last published result"
    );
}

#[test]
fn block_enter_is_not_consumed_by_an_open_completion_popup() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.settings.auto_pair_delimiters = true;
    app.document_mut().edit(CCursorRange::default(), |source| {
        *source = "#mi(`\\alp`)".into()
    });
    app.request_editor_completion(9, Rect::ZERO, true);
    assert!(!app.editor_completion.as_ref().unwrap().items.is_empty());
    app.document_mut()
        .edit(CCursorRange::default(), |source| *source = "```tex".into());
    let id = source_editor_id(&context);
    let mut state = egui::text_edit::TextEditState::default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(6))));
    state.store(&context, id);
    context
        .run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| {
                app.handle_editor_completion_keys(ui.ctx());
                assert!(app.editor_completion.is_none());
                assert!(ui.input(|input| input.key_pressed(egui::Key::Enter)));
            },
        )
        .drop_without_applying_deltas();
    assert_eq!(app.document().source(), "```tex");
}

#[test]
fn live_editor_pairs_fences_for_character_and_batched_text_events() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.snapshot_scene = None;
    app.settings.auto_pair_delimiters = true;
    app.document_mut().replace_unprojected_untitled("");
    let id = source_editor_id(&context);
    let frame = |app: &mut EditorApp, events| {
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 500.0))),
                    events,
                    ..Default::default()
                },
                |ui| app.show_editor(ui),
            )
            .drop_without_applying_deltas();
    };
    frame(&mut app, Vec::new());
    for (events, expected) in [
        (vec![egui::Event::Text("```".into())], "```".to_owned()),
        (
            vec![
                egui::Event::Text("`".into()),
                egui::Event::Text("`".into()),
                egui::Event::Text("`".into()),
            ],
            "```".to_owned(),
        ),
    ] {
        app.document_mut().replace_unprojected_untitled("");
        context.memory_mut(|memory| memory.request_focus(id));
        let mut state = egui::text_edit::TextEditState::load(&context, id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(0))));
        state.store(&context, id);
        frame(&mut app, events);
        assert_eq!(app.document().source(), &expected);
        context.memory_mut(|memory| memory.request_focus(id));
        let mut state = egui::text_edit::TextEditState::load(&context, id).unwrap();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(3))));
        state.store(&context, id);
        frame(
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(app.document().source(), "```\n\n```");
    }
}

#[test]
fn live_editor_pairs_a_fence_before_existing_document_content() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.snapshot_scene = None;
    app.settings.auto_pair_delimiters = true;
    app.document_mut()
        .replace_unprojected_untitled("before\n```tex\nafter\n```tex\n\\test=1\n```");
    let id = source_editor_id(&context);
    let frame = |app: &mut EditorApp, events| {
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 500.0))),
                    events,
                    ..Default::default()
                },
                |ui| app.show_editor(ui),
            )
            .drop_without_applying_deltas();
    };
    let caret = "before\n```tex".chars().count();
    frame(&mut app, Vec::new());
    context.memory_mut(|memory| memory.request_focus(id));
    let mut state = egui::text_edit::TextEditState::default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
    state.store(&context, id);
    frame(
        &mut app,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert_eq!(
        app.document().source(),
        "before\n```tex\n\n```\nafter\n```tex\n\\test=1\n```"
    );
}

#[test]
fn live_editor_pairs_a_typed_fence_in_the_middle_of_a_document() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.snapshot_scene = None;
    app.settings.auto_pair_delimiters = true;
    app.document_mut()
        .replace_unprojected_untitled("before\n\nafter");
    let id = source_editor_id(&context);
    let frame = |app: &mut EditorApp, events| {
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 500.0))),
                    events,
                    ..Default::default()
                },
                |ui| app.show_editor(ui),
            )
            .drop_without_applying_deltas();
    };
    frame(&mut app, Vec::new());
    let mut caret = "before\n".chars().count();
    context.memory_mut(|memory| memory.request_focus(id));
    let mut state = egui::text_edit::TextEditState::load(&context, id).unwrap();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
    state.store(&context, id);
    for ch in "```tex".chars() {
        context.memory_mut(|memory| memory.request_focus(id));
        let mut state = egui::text_edit::TextEditState::load(&context, id).unwrap();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
        state.store(&context, id);
        frame(&mut app, vec![egui::Event::Text(ch.to_string())]);
        caret += 1;
    }
    context.memory_mut(|memory| memory.request_focus(id));
    let mut state = egui::text_edit::TextEditState::load(&context, id).unwrap();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
    state.store(&context, id);
    frame(
        &mut app,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert_eq!(app.document().source(), "before\n```tex\n\n```\nafter");
}

#[test]
fn editor_diagnostics_become_one_based_inline_diagnostics() {
    let converted = tinymist_diagnostic(
        LspDiagnostic {
            range: LspRange {
                start: LspPosition::new(4, 7),
                end: LspPosition::new(4, 11),
            },
            severity: Some(LspDiagnosticSeverity::Warning),
            code: Some(serde_json::json!("deprecated")),
            source: Some("tinymist".to_owned()),
            message: "old syntax".to_owned(),
            raw: serde_json::json!({}),
        },
        DiagnosticSource::Main,
    );

    assert_eq!(converted.severity, DiagnosticSeverity::Warning);
    assert_eq!(converted.location.unwrap().line, 5);
    assert_eq!(converted.location.unwrap().column, 8);
    assert_eq!(
        converted.full_message(),
        "old syntax\ncode: \"deprecated\"\ntinymist"
    );
}

#[test]
fn ignored_tex_diagnostic_codes_are_filtered_without_disabling_other_results() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    app.document_mut().replace_untitled_kind(DocumentKind::Tex);
    app.settings.tex.badness_ignored_codes = vec!["redundant-script-braces".into()];
    app.tex_diagnostics[0] = vec![
        Diagnostic {
            correction: None,
            provider: Some("Badness".into()),
            severity: DiagnosticSeverity::Warning,
            source: DiagnosticSource::Main,
            location: None,
            message: "redundant braces around a single-token script argument".into(),
            details: vec!["Code: \"redundant-script-braces\"".into()],
        },
        Diagnostic {
            correction: None,
            provider: Some("Badness".into()),
            severity: DiagnosticSeverity::Warning,
            source: DiagnosticSource::Main,
            location: None,
            message: "other warning".into(),
            details: vec!["Code: \"other-warning\"".into()],
        },
    ];
    app.update_tex_diagnostics();
    assert_eq!(app.preview.editor_diagnostics.len(), 1);
    assert_eq!(app.preview.editor_diagnostics[0].message, "other warning");
}

#[test]
fn capture_scene_replacement_does_not_replace_the_batch_fixture() {
    let mut document = DocumentSession::new(
        tiptoptyp_core::document::WindowSessionId::new(1),
        "initial",
        DocumentKind::Typst,
    );
    document
        .replace_loaded(
            "original fixture".to_owned(),
            PathBuf::from("fixture.typ"),
            DocumentKind::Typst,
            Some(7),
        )
        .unwrap();
    let fixture = SceneDocument::capture(&document);
    let before = document.key();
    document.replace_untitled(r#"#set text(font: "")"#).unwrap();
    fixture.restore(&mut document);
    assert_eq!(document.source(), "original fixture");
    assert_eq!(document.path(), &Some(PathBuf::from("fixture.typ")));
    assert_eq!(document.disk_fingerprint(), Some(7));
    assert!(!document.is_dirty());
    assert_ne!(document.key(), before);
    assert_eq!(document.key().owner, before.owner);
}

#[test]
fn bracket_settings_controls_change_each_palette_and_can_be_disabled() {
    use crate::rainbow::{BracketFamily, BracketPalette, RainbowBrackets};
    use egui_kittest::{Harness, kittest::Queryable as _};
    let mut harness = Harness::builder()
        .with_size(Vec2::new(420.0, 360.0))
        .build_ui_state(
            settings_panel::show_bracket_controls,
            RainbowBrackets::default(),
        );
    harness.run();
    for family in BracketFamily::ALL {
        let picker = harness.get_by_role_and_label(egui::accesskit::Role::ComboBox, family.label());
        assert!(picker.rect().right() <= 420.0);
    }
    harness
        .get_by_role_and_label(
            egui::accesskit::Role::ComboBox,
            BracketFamily::Round.label(),
        )
        .click();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Orchid")
        .click();
    harness.run();
    assert_eq!(
        harness.state().palettes,
        [
            BracketPalette::Orchid,
            BracketPalette::Forest,
            BracketPalette::Sunset,
            BracketPalette::Orchid
        ]
    );
    harness.get_by_label("Rainbow brackets").click();
    harness.run();
    assert!(!harness.state().enabled);
    harness.get_by_label("Rainbow brackets").click();
    harness.run();
    assert!(harness.state().enabled);
    assert_eq!(harness.state().palettes[0], BracketPalette::Orchid);
}
#[test]
fn settings_is_root_owned_and_secondary_requests_never_create_a_viewport() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    context.set_embed_viewports(false);
    let mut root = EditorApp::dormant_for_tests(&context, directory.path().into());
    let child = crate::child_view::child_viewport_id(egui::ViewportId::ROOT, "tiptoptyp-settings");
    for id in [1, 2] {
        let owner = egui::ViewportId::from_hash_of(id);
        let mut secondary =
            EditorApp::dormant_window_for_tests(&context, directory.path().into(), owner);
        secondary.request_settings(SettingsDestination::Current);
        assert!(!secondary.settings_visible);
        assert_eq!(
            secondary.take_settings_open_request(),
            Some(SettingsDestination::Current)
        );
        assert!(
            secondary.take_settings_open_request().is_none(),
            "request is drained once"
        );
        let mut raw = egui::RawInput {
            viewport_id: owner,
            ..Default::default()
        };
        raw.viewports.insert(owner, Default::default());
        let output = context.run_ui(raw, |ui| secondary.show_settings_window(ui.ctx(), None));
        assert!(
            !output
                .viewport_output
                .contains_key(&crate::child_view::child_viewport_id(
                    owner,
                    "tiptoptyp-settings"
                ))
        );
        output.drop_without_applying_deltas();
        let output = context.run_ui(egui::RawInput::default(), |ui| {
            root.open_global_settings(ui.ctx(), SettingsDestination::Current);
            root.show_settings_window(ui.ctx(), None);
        });
        assert!(
            root.settings_visible,
            "opening again raises, rather than toggles off"
        );
        assert_eq!(output.viewport_output[&child].builder.visible, Some(true));
        output.drop_without_applying_deltas();
    }
}

#[test]
fn closed_last_document_can_render_hidden_host_and_reopen_settings() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    context.set_embed_viewports(false);
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    let frame = eframe::Frame::_new_kittest();
    app.request_window_resume();
    assert!(app.lifecycle.activate());
    let root = directory.path().to_owned();
    let snapshot = Arc::new(WorkspaceSnapshot {
        nodes: vec![WorkspaceNode {
            name: "main.typ".into(),
            path: root.join("main.typ"),
            relative_path: "main.typ".into(),
            kind: crate::workspace::WorkspaceNodeKind::File,
            children: Vec::new(),
        }],
        root,
    });
    let old_snapshot = Arc::downgrade(&snapshot);
    app.workspace = Some(WorkspaceTree::from_shared(Arc::clone(&snapshot)));
    let mut queries = app.explorer.take_queries();
    queries[ExplorerSection::Files.index()] = "main".into();
    app.explorer.set_queries(queries);
    app.explorer.hide();
    let _ = app.explorer.filter_workspace(Some(&snapshot), "main");
    drop(snapshot);
    app.finish_window_close();
    assert!(
        old_snapshot.upgrade().is_none(),
        "a dormant host must release filtered filesystem snapshots without another Explorer paint"
    );
    assert_eq!(app.explorer.query(ExplorerSection::Files), "main");
    assert!(app.tabs.is_empty());
    assert_eq!(app.document().kind(), DocumentKind::Text);
    assert!(app.document().source().is_empty());
    assert!(app.document().path().is_none());
    for visible in [false, true, false] {
        app.settings_visible = visible;
        context
            .run_ui(egui::RawInput::default(), |ui| {
                app.hidden_host_ui(ui.ctx(), Some(&frame));
            })
            .drop_without_applying_deltas();
        assert!(!app.needs_visible_window());
    }
    app.request_window_resume();
    assert!(app.lifecycle.activate());
    context
        .run_ui(egui::RawInput::default(), |ui| {
            app.show_settings_window(ui.ctx(), Some(&frame));
        })
        .drop_without_applying_deltas();
}

#[test]
fn dormant_settings_surface_survives_document_resume_and_close() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    context.set_embed_viewports(false);
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    let frame = eframe::Frame::_new_kittest();
    let child = scoped_child_viewport_id(&context, "tiptoptyp-settings");
    let mut output = context.run_ui(egui::RawInput::default(), |ui| {
        app.register_dormant_settings(ui.ctx(), Some(&frame));
    });
    assert_eq!(output.viewport_output[&child].builder.visible, Some(false));
    output.textures_delta.clear();
    app.request_window_resume();
    assert!(app.lifecycle.activate());
    for visible in [false, true, false] {
        app.settings_visible = visible;
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            app.show_settings_window(ui.ctx(), Some(&frame));
        });
        assert_eq!(
            output.viewport_output[&child].builder.visible,
            Some(visible)
        );
        output.textures_delta.clear();
    }
}

#[test]
fn problem_message_and_provider_share_a_bounded_row() {
    for width in [80.0, 180.0, 500.0] {
        for details in [false, true] {
            let (message, provider) = problem_text_widths(width, 300.0, details, 6.0);
            let allocated = message + provider + 6.0 + if details { 24.0 } else { 0.0 };
            assert!(message > 0.0 && provider > 0.0);
            assert!(allocated <= width + 0.001, "{width}: {allocated}");
        }
    }
    assert_eq!(problem_text_widths(100.0, 0.0, false, 6.0), (100.0, 0.0));
    assert!(!problem_is_detail("Code: redundant-script-braces"));
    assert!(problem_is_detail("Hint: remove these braces"));
}

#[test]
fn drop_banner_fits_text_and_stays_inside_small_panels() {
    for width in [80.0, 240.0, 1000.0] {
        let available = Rect::from_min_size(Pos2::new(20.0, 30.0), Vec2::new(width, 400.0));
        let banner = explorer_view::file_drop_hint_rect(available, Vec2::new(120.0, 18.0));
        assert_eq!(banner.width(), width.min(136.0));
        assert_eq!(banner.height(), 30.0);
        assert_eq!(banner.center(), available.center());
        assert!(available.contains_rect(banner));
    }
}

#[derive(Debug)]
struct TestDroppedFile(PathBuf);
impl egui::DroppedFile for TestDroppedFile {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        unreachable!("routing does not read file bytes")
    }
}

#[test]
fn repeated_drops_queue_while_a_dialog_is_open_and_are_consumed_once() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
    app.rename_dialog = Some(RenameDialog {
        path: root.path().join("old.typ"),
        name: "new.typ".into(),
        focus: false,
        create: false,
        error: None,
        edit_events: Vec::new(),
    });
    for name in ["first.typ", "second.typ", "third.typ"] {
        context
            .run_ui(
                egui::RawInput {
                    dropped_files: vec![std::sync::Arc::new(TestDroppedFile(
                        root.path().join(name),
                    ))],
                    ..Default::default()
                },
                |ui| {
                    let id = viewport_scoped_id(ui.ctx(), "file-drop-target");
                    ui.ctx()
                        .data_mut(|data| data.insert_temp(id, FileDropTarget::Editor));
                    app.handle_dropped_file(ui.ctx());
                    app.handle_dropped_file(ui.ctx());
                },
            )
            .drop_without_applying_deltas();
    }
    assert_eq!(app.queued_file_drops.len(), 3);
    assert!(app.queued_open_requests.is_empty());
    app.rename_dialog = None;
    for _ in 0..3 {
        app.handle_dropped_file(&context);
    }
    assert!(app.queued_file_drops.is_empty());
    assert_eq!(
        app.queued_open_requests
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap())
            .collect::<Vec<_>>(),
        ["first.typ", "second.typ", "third.typ"]
    );
}

#[test]
fn native_drag_position_overrides_a_stale_egui_pointer() {
    let context = egui::Context::default();
    context
        .run_ui(
            egui::RawInput {
                events: vec![egui::Event::PointerMoved(Pos2::new(10.0, 10.0))],
                ..Default::default()
            },
            |ui| {
                let id = viewport_scoped_id(ui.ctx(), "native-file-drag-pointer");
                ui.ctx()
                    .data_mut(|data| data.insert_temp(id, Pos2::new(250.0, 80.0)));
                assert_eq!(file_drop_pointer(ui.ctx()), Some(Pos2::new(250.0, 80.0)));
            },
        )
        .drop_without_applying_deltas();
}

#[test]
fn toolbar_styles_preserve_accessible_actions() {
    use egui_kittest::{Harness, kittest::Queryable};
    for style in crate::settings::ToolbarStyle::ALL {
        let mut harness = Harness::new_ui(|ui| {
            for (icon, label) in [
                (UiIcon::Search, "Find"),
                (UiIcon::Pause, "Pause"),
                (UiIcon::Play, "Resume"),
                (UiIcon::Compile, "Compile"),
                (UiIcon::Spanner, "Settings"),
            ] {
                icons::toolbar_button(ui, true, false, icon, label, style, false);
            }
        });
        harness.run();
        for label in ["Find", "Pause", "Resume", "Compile", "Settings"] {
            assert!(harness.get_by_label(label).rect().width() > 0.0);
        }
    }
}

#[test]
fn selected_tree_icons_keep_visible_theme_strokes() {
    for folder in [false, true] {
        let context = egui::Context::default();
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            ui.visuals_mut().widgets.noninteractive.fg_stroke = egui::Stroke::NONE;
            ui.visuals_mut().widgets.inactive.fg_stroke = egui::Stroke::NONE;
            let mut child = ui.new_child(
                egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, Vec2::splat(24.0))),
            );
            explorer_view::paint_tree_icon(&mut child, folder);
        });
        output.textures_delta.clear();
        let strokes: Vec<egui::epaint::PathStroke> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect) => Some(rect.stroke.into()),
                egui::Shape::LineSegment { stroke, .. } => Some((*stroke).into()),
                egui::Shape::Path(path) => Some(path.stroke.clone()),
                _ => None,
            })
            .collect();
        assert!(!strokes.is_empty());
        assert!(strokes.iter().all(|stroke| !stroke.is_empty()));
        output.drop_without_applying_deltas();
    }
}

#[test]
fn toolbar_style_defaults_to_icons_and_roundtrips_each_choice() {
    assert_eq!(
        AppSettings::default().toolbar_style,
        crate::settings::ToolbarStyle::Icons
    );
    for toolbar_style in crate::settings::ToolbarStyle::ALL {
        let settings = AppSettings {
            toolbar_style,
            ..Default::default()
        };
        let restored: AppSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(restored.toolbar_style, toolbar_style);
    }
}

fn compact_problems_harness() -> egui_kittest::Harness<'static, EditorApp> {
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, std::env::temp_dir());
    app.document_mut()
        .replace_unprojected_untitled("first\nsecond\nthird");
    app.preview.diagnostics = vec![Diagnostic {
        correction: None,
        provider: Some("Badness".into()),
        severity: DiagnosticSeverity::Warning,
        source: DiagnosticSource::Main,
        location: Some(DiagnosticLocation { line: 2, column: 1 }),
        message: "Redundant braces".into(),
        details: vec![
            "Code: redundant-script-braces".into(),
            "Hint: remove these braces".into(),
        ],
    }];
    let mut harness = egui_kittest::Harness::builder()
        .with_step_dt(0.01)
        .with_size(Vec2::new(900.0, 400.0))
        .build_ui_state(|ui, app: &mut EditorApp| app.show_problems(ui), app);
    harness.run();
    harness
}

#[test]
fn problems_details_are_explicit_and_collapsed_without_losing_provider_or_message() {
    use egui_kittest::kittest::Queryable as _;
    let mut harness = compact_problems_harness();
    harness.get_by_label("Redundant braces");
    harness.get_by_label("Badness · Code: redundant-script-braces");
    assert!(
        harness
            .query_by_label("Hint: remove these braces")
            .is_none()
    );
    let header = harness.get_by_label("Redundant braces").rect();
    harness.get_by_label("Show diagnostic details").click();
    harness.run();
    harness.get_by_label("Hint: remove these braces");
    assert_eq!(harness.get_by_label("Redundant braces").rect(), header);
    assert!(harness.state().pending_editor_selection.is_none());
    harness.get_by_label("Hide diagnostic details").click();
    harness.run();
    assert!(
        harness
            .query_by_label("Hint: remove these braces")
            .is_none()
    );
    assert!(harness.state().pending_editor_selection.is_none());
    assert_eq!(harness.state().preview.diagnostics[0].details.len(), 2);
}

#[test]
fn problems_metadata_and_disclosure_stay_right_aligned_for_short_and_wrapped_messages() {
    use egui_kittest::kittest::Queryable as _;
    let mut harness = compact_problems_harness();
    for width in [900.0, 360.0] {
        harness.set_size(Vec2::new(width, 500.0));
        harness.state_mut().preview.diagnostics[0].message = "Short".into();
        harness.run();
        let provider = harness
            .get_by_label("Badness · Code: redundant-script-braces")
            .rect();
        let disclosure = harness.get_by_label("Show diagnostic details").rect();
        let message = "A longer diagnostic message that wraps across a few lines. ".repeat(3);
        harness.state_mut().preview.diagnostics[0].message = message.clone();
        harness.run();
        let wrapped = harness.get_by_label(&message).rect();
        let next_provider = harness
            .get_by_label("Badness · Code: redundant-script-braces")
            .rect();
        let next_disclosure = harness.get_by_label("Show diagnostic details").rect();
        assert!(
            (next_provider.right() - provider.right()).abs() <= 0.1,
            "provider shifted at {width}: {provider:?} -> {next_provider:?}"
        );
        assert!(
            (next_disclosure.right() - disclosure.right()).abs() <= 0.1,
            "disclosure shifted at {width}: {disclosure:?} -> {next_disclosure:?}"
        );
        assert!(
            next_disclosure.right() <= width && next_disclosure.right() >= width - 24.0,
            "disclosure is not at the panel edge: {next_disclosure:?}"
        );
        assert!(wrapped.width() > 40.0 && wrapped.right() <= next_provider.left() + 0.1);
        assert!(next_provider.right() <= next_disclosure.left() + 0.1);
    }
}

#[test]
fn problems_distinct_codes_have_separate_disclosures_and_repeated_rows_have_unique_widgets() {
    use egui_kittest::kittest::Queryable as _;
    let mut harness = compact_problems_harness();
    let mut first = harness.state().preview.diagnostics[0].clone();
    first.details = vec!["Code: first".into(), "Hint: first diagnostic".into()];
    let mut second = first.clone();
    second.details = vec!["Code: second".into(), "Hint: second diagnostic".into()];
    harness.state_mut().preview.diagnostics = vec![first.clone(), second];
    harness.state_mut().mark_diagnostics_changed();
    harness.run();
    assert_eq!(
        harness.get_all_by_label("Show diagnostic details").count(),
        2
    );
    harness
        .get_all_by_label("Show diagnostic details")
        .next()
        .unwrap()
        .click();
    harness.run();
    harness.get_by_label("Hint: first diagnostic");
    assert!(harness.query_by_label("Hint: second diagnostic").is_none());
    harness.state_mut().preview.editor_diagnostics = vec![first];
    harness.state_mut().mark_diagnostics_changed();
    harness.run();
    assert_eq!(harness.get_all_by_label("Redundant braces").count(), 3);
    assert_eq!(
        harness.get_all_by_label("Hide diagnostic details").count(),
        2
    );
    assert!(harness.state().pending_editor_selection.is_none());
}

#[test]
fn problems_copy_includes_collapsed_details() {
    use egui_kittest::kittest::Queryable as _;
    let mut harness = compact_problems_harness();
    harness.get_by_label("Redundant braces").click_secondary();
    harness.run();
    let position = harness.get_by_label("Copy diagnostic").rect().center();
    harness.event(egui::Event::PointerMoved(position));
    harness.step();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }
    let expected = harness.state().preview.diagnostics[0].full_message();
    assert!(
        harness
            .output()
            .platform_output
            .commands
            .iter()
            .any(|command| {
                matches!(command, egui::OutputCommand::CopyText(text) if text == &expected)
            })
    );
    // Source navigation is exercised through real double-clicks by the
    // desktop diagnostics journey; this check covers the Copy menu itself.
    assert!(harness.state().pending_editor_selection.is_none());
}

#[test]
fn problems_paints_provider_beside_a_taller_location_label() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
    app.preview.diagnostics = vec![Diagnostic {
        correction: None,
        provider: Some("Tectonic".into()),
        severity: DiagnosticSeverity::Warning,
        source: DiagnosticSource::Main,
        location: Some(DiagnosticLocation {
            line: 173,
            column: 1,
        }),
        message: "Overfull box".into(),
        details: Vec::new(),
    }];
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 200.0))),
            ..Default::default()
        },
        |ui| {
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Monospace, egui::FontId::monospace(24.0));
            app.show_problems(ui);
        },
    );
    assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "Tectonic")));
    output.drop_without_applying_deltas();
}

#[test]
fn workspace_switch_opens_source_first_without_a_pdf_detour() {
    let context = egui::Context::default();
    let old = tempfile::tempdir().unwrap();
    let new = tempfile::tempdir().unwrap();
    let source = new.path().join("first.typ");
    std::fs::write(&source, "= First after switching").unwrap();
    let pdf = old.path().join("previous.pdf");
    std::fs::write(&pdf, crate::pdf::test_pdf()).unwrap();
    let mut app = EditorApp::dormant_for_tests(&context, old.path().into());
    assert!(app.load_path(pdf));
    app.explorer.select_path(old.path().join("stale.typ"));
    app.finish_open_folder_selection(new.path().into(), &context);
    assert!(app.explorer.selected_path().is_none());
    assert_eq!(app.workspace_root, new.path().canonicalize().unwrap());
    assert!(app.tabs.is_empty());
    assert!(app.tabs.preview_id().is_none());
    assert!(app.document().path().is_none());
    app.queue_open_path(source.clone());
    app.execute_pending_document_action(&context, None);
    assert_eq!(
        app.document().path().as_deref(),
        Some(source.canonicalize().unwrap().as_path())
    );
    assert!(app.document().kind().is_typst());
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.tabs.preview_id(), app.tabs.active_id());
    assert_eq!(
        app.tabs.current_record().workspace,
        new.path().canonicalize().unwrap()
    );
}

#[test]
fn failed_tinymist_never_starts_a_pdf_renderer() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
    app.preview = PreviewController::new(false, PreviewPreference::Interactive);
    app.preview.tinymist_state = ServiceState::Failed("unavailable".into());
    assert!(!app.pdfium_preview_requested());
    assert!(!app.preview_processing_enabled());
    assert!(
        app.preview_status_snapshot()
            .failure_reason()
            .unwrap()
            .contains("unavailable")
    );
}

#[test]
fn native_find_child_routes_query_and_escape_to_its_owner() {
    use std::cell::RefCell;
    let context = egui::Context::default();
    context.set_embed_viewports(false);
    let events = RefCell::new(Vec::new());
    let child = scoped_child_viewport_id(&context, find_bar::VIEWPORT_SALT);
    let directory = tempfile::tempdir().unwrap();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    app.document_mut()
        .replace_unprojected_untitled("alpha beta alpha");
    app.snapshot_scene = None;
    app.open_find(false);
    let owner = |app: &mut EditorApp, focused| {
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 600.0))),
            ..Default::default()
        };
        let info = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
        info.inner_rect = input.screen_rect;
        info.focused = Some(focused);
        context.run_ui(input, |ui| {
            ui.set_max_width(300.0);
            app.show_editor(ui);
        })
    };
    let frame = |app: &mut EditorApp| {
        let output = owner(app, true);
        let viewport = &output.viewport_output[&child];
        assert!(viewport.class == egui::ViewportClass::Deferred);
        assert_eq!(viewport.parent, egui::ViewportId::ROOT);
        assert!(viewport.builder.inner_size.unwrap().x > 300.0);
        let callback = viewport.viewport_ui_cb.clone().unwrap();
        let mut input = egui::RawInput {
            viewport_id: child,
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                viewport.builder.inner_size.unwrap(),
            )),
            events: std::mem::take(&mut *events.borrow_mut()),
            ..Default::default()
        };
        input.viewports.insert(
            child,
            egui::ViewportInfo {
                parent: Some(egui::ViewportId::ROOT),
                focused: Some(true),
                ..Default::default()
            },
        );
        output.drop_without_applying_deltas();
        let owner_frames = context.cumulative_frame_nr_for(egui::ViewportId::ROOT);
        context
            .run_ui(input, |ui| callback(ui))
            .drop_without_applying_deltas();
        assert_eq!(
            context.cumulative_frame_nr_for(egui::ViewportId::ROOT),
            owner_frames
        );
        owner(app, true).drop_without_applying_deltas();
    };
    frame(&mut app);
    events.borrow_mut().push(egui::Event::Text("alpha".into()));
    frame(&mut app);
    assert_eq!(app.find_bar.query, "alpha");
    assert_eq!(app.find_bar.search.selected_ordinal(), Some(1));
    assert_eq!(app.document().source(), "alpha beta alpha");
    // Native child key events do not necessarily survive until the owner's
    // next pass. Consume search shortcuts inside the child that received them.
    for (key, expected_case, expected_regex) in [
        (egui::Key::C, false, false),
        (egui::Key::X, false, true),
        (egui::Key::C, true, true),
        (egui::Key::X, true, false),
    ] {
        events.borrow_mut().push(egui::Event::ModifiersChanged(
            Modifiers::COMMAND | Modifiers::ALT,
        ));
        events.borrow_mut().push(if key == egui::Key::C {
            egui::Event::Copy
        } else {
            egui::Event::Cut
        });
        frame(&mut app);
        assert!(app.find_bar.visible);
        assert_eq!(app.find_bar.case_sensitive, expected_case);
        assert_eq!(app.find_bar.regex, expected_regex);
        assert_eq!(app.document().source(), "alpha beta alpha");
    }
    for (modifiers, selected) in [
        (Modifiers::COMMAND, 1),
        (Modifiers::COMMAND, 2),
        (Modifiers::COMMAND | Modifiers::SHIFT, 1),
    ] {
        events.borrow_mut().push(egui::Event::Key {
            key: egui::Key::G,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        });
        frame(&mut app);
        assert_eq!(app.find_bar.search.selected_ordinal(), Some(selected));
        events.borrow_mut().push(egui::Event::Key {
            key: egui::Key::G,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers,
        });
        frame(&mut app);
    }
    let child_frames = context.cumulative_frame_nr_for(child);
    app.find_bar.child_focused = false;
    app.find_bar
        .fixture_blurred_since(Instant::now() - Duration::from_secs(1));
    let output = owner(&mut app, false);
    assert_eq!(output.viewport_output[&child].builder.visible, Some(false));
    assert_eq!(context.cumulative_frame_nr_for(child), child_frames);
    output.drop_without_applying_deltas();
    assert!(
        app.find_bar.visible,
        "hiding must retain the search session"
    );
    assert_eq!(app.find_bar.query, "alpha");
    events.borrow_mut().push(egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    frame(&mut app);
    assert!(!app.find_bar.visible);
    for _ in 0..3 {
        app.open_find(false);
        frame(&mut app);
        events.borrow_mut().push(egui::Event::Key {
            key: egui::Key::F,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        });
        frame(&mut app);
        assert!(
            !app.find_bar.visible,
            "one Cmd+F closes the focused native popup"
        );
    }
    assert_eq!(
        context.memory(|memory| memory.focused()),
        Some(source_editor_id(&context))
    );
}

#[test]
fn native_find_edit_commands_do_not_target_the_still_focused_source_widget() {
    let context = egui::Context::default();
    let directory = tempfile::tempdir().unwrap();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    let child =
        crate::child_view::child_viewport_id(egui::ViewportId::ROOT, find_bar::VIEWPORT_SALT);
    let mut input = egui::RawInput::default();
    input.viewports.insert(
        child,
        egui::ViewportInfo {
            parent: Some(egui::ViewportId::ROOT),
            focused: Some(true),
            ..Default::default()
        },
    );
    context.run_ui(input, |ui| {
        let editor = source_editor_id(ui.ctx());
        ui.ctx().memory_mut(|memory| memory.request_focus(editor));
        assert_eq!(focused_input_viewport(ui.ctx()), child);
        assert!(app.route_edit_command_to_focused_widget(AppCommand::SelectAll, ui.ctx(), child));
        assert!(app.find_bar.edit_events.iter().any(|event| matches!(event, egui::Event::Key { key: egui::Key::A, modifiers, .. } if modifiers.command)));
    }).drop_without_applying_deltas();
}

#[test]
fn folding_nested_typst_controls_stay_on_headers_after_click() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    struct FoldState {
        app: EditorApp,
        fonts_ready: bool,
        _root: tempfile::TempDir,
    }
    let source = concat!(
        "#import \"@preview/theoretic:0.4.0\"\n",
        "#import theoretic.presets.basic: *\n\n\n\n",
        "#let todo(it) = {\n",
        "  let hclr = yellow.lighten(30%)\n",
        "  show math.equation: it => box(fill: hclr, it, outset: 3pt)\n",
        "  highlight(\n",
        "    fill: hclr,\n",
        "    text(fill: red.darken(10%), { strong[TODO:] + \" \" + it }),\n",
        "  )\n",
        "}\n\n\n",
        "#set text(lang: \"en\", region: \"uk\")\n",
        "#set page(numbering: \"1\", number-align: center + bottom)\n",
        "#set heading(numbering: \"1.\")\n",
        "#show link: set text(fill: blue)\n",
        "#show ref: set text(fill: green.darken(40%))\n\n",
        "#show: equate.with(\n  number: true,\n  sub-number: true,\n)\n"
    );
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
    app.document_mut().replace_loaded_unprojected(
        source.into(),
        root.path().join("sample.typ"),
        DocumentKind::Typst,
        None,
    );
    app.settings.line_numbers = true;
    let mut harness = Harness::builder()
        .with_size(Vec2::new(500.0, 900.0))
        .build_ui_state(
            |ui, state: &mut FoldState| {
                if !state.fonts_ready {
                    theme::configure_editor_fonts(
                        ui.ctx(),
                        Default::default(),
                        Default::default(),
                        false,
                        400,
                        400,
                        None,
                    );
                    state.fonts_ready = true;
                    return;
                }
                state.app.show_editor(ui);
            },
            FoldState {
                app,
                fonts_ready: false,
                _root: root,
            },
        );
    harness.run();
    assert!(harness.query_by_label("Collapse line 5").is_none());
    assert!(harness.query_by_label("Collapse line 12").is_none());
    assert!(harness.query_by_label("Collapse line 6").is_some());
    assert!(harness.query_by_label("Collapse line 9").is_some());
    harness.get_by_label("Collapse line 6").click();
    // The caret attention cue intentionally repaints for a short interval.
    harness.run_steps(4);
    assert!(harness.state().app.folding().is_collapsed(5));
    assert!(harness.query_by_label("Expand line 6").is_some());
    assert!(harness.query_by_label("Collapse line 9").is_none());
    assert!(harness.query_by_label("Collapse line 22").is_some());
}

#[test]
fn visible_fold_controls_match_source_cursors_across_wraps_and_collapsed_rows() {
    let mut source = "\n\n#let α = {\n  a very long wrapped line with 🙂 and more words than fit\n  [body]\n}\n\n#let β = {\n  [body]\n}\n".repeat(8);
    let parsed = typst_syntax::Source::detached(source.clone());
    let mut folding = crate::folding::Folding::default();
    folding.prepare(
        DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(1), 0, 0),
        Arc::from(source.as_str()),
        &crate::editor_features::context_regions(&parsed, &source),
    );
    let context = egui::Context::default();
    context
        .run_ui(Default::default(), |ui| {
            let mut output = egui::TextEdit::multiline(&mut source)
                .desired_width(100.0)
                .show(ui);
            let unfolded = Arc::clone(&output.galley);
            output.galley_pos = egui::pos2(40.0, -17.0);
            for fold_all in [false, true] {
                if fold_all {
                    folding.collapse_all();
                }
                output.galley = folding.layout(Arc::clone(&unfolded));
                let cursors = editor_layout::CursorIndex::new(&output.galley);
                for top in [0.0, 160.0, 435.0] {
                    let clip = Rect::from_min_size(egui::pos2(0.0, top), egui::vec2(300.0, 90.0));
                    for position in [
                        (|region: &crate::folding::FoldRegion| region.header) as fn(&_) -> _,
                        |region| region.hidden_chars.start - 1,
                    ] {
                        let expected = folding
                            .regions
                            .iter()
                            .filter_map(|region| {
                                let row = output
                                    .galley
                                    .layout_from_cursor(CCursor::new(position(region)))
                                    .row;
                                let rect = output.galley.rows[row]
                                    .rect()
                                    .translate(output.galley_pos.to_vec2());
                                (rect.height() > 0.0 && clip.intersects(rect))
                                    .then_some((region, rect))
                            })
                            .collect::<Vec<_>>();
                        let actual =
                            visible_fold_rows(&output, &cursors, &folding.regions, clip, position)
                                .collect::<Vec<_>>();
                        assert_eq!(actual, expected, "collapsed={fold_all}, top={top}");
                    }
                }
            }
        })
        .drop_without_applying_deltas();
}

#[test]
#[ignore = "opt-in source decoration frame measurement"]
fn source_decoration_frame_probe() {
    use std::{hint::black_box, time::Instant};

    let mut source = (0..5_000)
        .map(|n| format!("#let f{n} = {{\n  [text]\n}}\n"))
        .collect::<String>();
    let parsed = typst_syntax::Source::detached(source.clone());
    let mut folding = crate::folding::Folding::default();
    folding.prepare(
        DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(1), 0, 0),
        Arc::from(source.as_str()),
        &crate::editor_features::context_regions(&parsed, &source),
    );
    assert_eq!(folding.regions.len(), 5_000);
    let context = egui::Context::default();
    context
        .run_ui(Default::default(), |ui| {
            let output = egui::TextEdit::multiline(&mut source)
                .desired_width(850.0)
                .show(ui);
            let galley = &output.galley;
            let cursors = editor_layout::CursorIndex::new(galley);
            let mut samples = [Vec::new(), Vec::new()];
            for n in 0..13 {
                let clip = Rect::from_min_size(
                    egui::pos2(
                        0.0,
                        output.galley_pos.y + galley.size().y * (n as f32 + 1.0) / 16.0,
                    ),
                    egui::vec2(850.0, 500.0),
                );
                let mut results = [Vec::new(), Vec::new()];
                for lane in [n % 2, 1 - n % 2] {
                    let started = Instant::now();
                    for _ in 0..48 {
                        results[lane] = if lane == 0 {
                            // Previous paint path derived every header's row before culling.
                            let mut row = 0;
                            let mut start = 0;
                            let mut indices = Vec::with_capacity(folding.regions.len());
                            for region in &folding.regions {
                                while row + 1 < galley.rows.len()
                                    && region.header
                                        > start + galley.rows[row].char_count_excluding_newline().0
                                {
                                    start += galley.rows[row].char_count_including_newline().0;
                                    row += 1;
                                }
                                indices.push(row);
                            }
                            folding
                                .regions
                                .iter()
                                .zip(indices)
                                .filter_map(|(region, row)| {
                                    let rect = galley.rows[row]
                                        .rect()
                                        .translate(output.galley_pos.to_vec2());
                                    (rect.height() > 0.0 && clip.intersects(rect))
                                        .then_some((region.line, rect))
                                })
                                .collect()
                        } else {
                            visible_fold_rows(&output, &cursors, &folding.regions, clip, |region| {
                                region.header
                            })
                            .map(|(region, rect)| (region.line, rect))
                            .collect()
                        };
                        black_box(&results[lane]);
                    }
                    let elapsed = started.elapsed().as_secs_f64() * 1_000_000.0 / 48.0;
                    if n >= 2 {
                        samples[lane].push(elapsed);
                    }
                }
                assert_eq!(results[0], results[1], "visible fold targets differ");
            }
            println!(
                "fixture_bytes={} regions={} rows={} fold_us sequential={:?} visible={:?}",
                source.len(),
                folding.regions.len(),
                galley.rows.len(),
                samples[0],
                samples[1],
            );
        })
        .drop_without_applying_deltas();
}

#[test]
fn preview_source_search_wraps_and_preserves_unicode_scalar_positions() {
    let source = "Été and été";
    let first = find_next_preview_source(source, "été", 0).unwrap();
    assert_eq!(first.0, 0);
    let second = find_next_preview_source(source, "été", first.1).unwrap();
    assert_eq!(second.0, 8);
    assert_eq!(
        find_next_preview_source(source, "été", second.1).unwrap().0,
        0
    );
}

#[test]
fn live_editor_input_preferences_preserve_paste_and_apply_to_typing() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.snapshot_scene = None;
    let id = source_editor_id(&context);
    let frame = |app: &mut EditorApp, events| {
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 500.0))),
                    events,
                    ..Default::default()
                },
                |ui| app.show_editor(ui),
            )
            .drop_without_applying_deltas();
    };
    let key = |shift| egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: if shift {
            Modifiers::SHIFT
        } else {
            Modifiers::NONE
        },
    };
    app.document_mut().replace_unprojected_untitled("");
    frame(&mut app, vec![]);
    for width in [2, 4, 7, 0] {
        app.settings.indent_spaces = width;
        app.document_mut().replace_unprojected_untitled("");
        context.memory_mut(|m| m.request_focus(id));
        let mut state = egui::text_edit::TextEditState::load(&context, id).unwrap();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(0))));
        state.store(&context, id);
        frame(&mut app, vec![]); // Let TextEdit install its Tab focus lock.
        frame(&mut app, vec![key(false)]);
        let expected = if width == 0 {
            "\t".to_owned()
        } else {
            " ".repeat(width as usize)
        };
        assert_eq!(app.document().source(), &expected);
        frame(&mut app, vec![key(true)]);
        assert_eq!(app.document().source(), "");
        frame(&mut app, vec![egui::Event::Paste("\t".into())]);
        assert_eq!(app.document().source(), "\t");
    }
    for ascii in [false, true] {
        app.settings.ascii_punctuation = ascii;
        app.document_mut().replace_unprojected_untitled("");
        context.memory_mut(|m| m.request_focus(id));
        let mut state = egui::text_edit::TextEditState::load(&context, id).unwrap();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(0))));
        state.store(&context, id);
        frame(&mut app, vec![egui::Event::Text("字。！".into())]);
        assert_eq!(
            app.document().source(),
            if ascii { "字.!" } else { "字。！" }
        );
        frame(&mut app, vec![egui::Event::Paste("。".into())]);
        assert!(app.document().source().ends_with('。'));
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[test]
fn native_preview_load_invalidates_queued_palette_even_when_preview_is_hidden() {
    let context = egui::Context::default();
    let directory = tempfile::tempdir().unwrap();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    app.webview_style = Some(app.preview_webview_style(&context));
    assert!(!app.interactive_preview_active());
    app.handle_web_action(r#"{"type":"preview-loaded"}"#);
    assert_eq!(app.webview_style, None);
    // A delayed notification only invalidates delivery, never the latest theme.
    app.preview.dark = true;
    app.handle_web_action(r#"{"type":"preview-loaded"}"#);
    assert!(app.preview.dark);
}

#[test]
fn linked_snippet_text_edit_replaces_both_fields_in_one_undo() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
    app.document_mut().replace_unprojected_untitled("env");
    app.settings.snippets = vec![crate::snippets::Snippet {
        prefix: "env".into(),
        description: "environment".into(),
        language: crate::snippets::Language::Both,
        enabled: true,
        placeholder_open: "{{".into(),
        placeholder_close: "}}".into(),
        body: "begin{{{1:name}}}\nend{{{1}}}{{0}}".into(),
        scope: crate::snippets::Scope::Anywhere,
        line_start: false,
    }];
    app.pending_editor_selection = Some(EditorSelection::Focus(3..3));
    context
        .run_ui(Default::default(), |ui| app.show_editor(ui))
        .drop_without_applying_deltas();
    app.request_editor_completion(3, Rect::ZERO, true);
    app.apply_editor_completion(0, &context);
    context
        .run_ui(Default::default(), |ui| app.show_editor(ui))
        .drop_without_applying_deltas();
    assert_eq!(app.document().source(), "begin{name}\nend{name}");
    context
        .run_ui(
            egui::RawInput {
                events: vec![egui::Event::Text("enumerate".into())],
                ..Default::default()
            },
            |ui| app.show_editor(ui),
        )
        .drop_without_applying_deltas();
    assert_eq!(app.document().source(), "begin{enumerate}\nend{enumerate}");
    app.undo_editor(&context, false);
    assert_eq!(app.document().source(), "begin{name}\nend{name}");
    app.undo_editor(&context, true);
    assert_eq!(app.document().source(), "begin{enumerate}\nend{enumerate}");
}

#[test]
fn live_editor_surrounds_selected_unicode_text() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.snapshot_scene = None;
    let id = source_editor_id(&context);
    let frame = |app: &mut EditorApp, events| {
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 500.0))),
                    events,
                    ..Default::default()
                },
                |ui| app.show_editor(ui),
            )
            .drop_without_applying_deltas();
    };
    for kind in [DocumentKind::Typst, DocumentKind::Tex, DocumentKind::Text] {
        for (open, close) in [
            ('(', ')'),
            ('[', ']'),
            ('{', '}'),
            ('$', '$'),
            ('"', '"'),
            ('*', '*'),
            ('_', '_'),
            ('`', '`'),
        ] {
            app.document_mut().replace_loaded_unprojected(
                "α🦀 words".into(),
                directory.path().join("fixture"),
                kind,
                None,
            );
            frame(&mut app, Vec::new());
            context.memory_mut(|m| m.request_focus(id));
            let mut state = egui::text_edit::TextEditState::load(&context, id).unwrap();
            state
                .cursor
                .set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(8))));
            state.store(&context, id);
            frame(&mut app, vec![egui::Event::Text(open.to_string())]);
            assert_eq!(app.document().source(), &format!("{open}α🦀 words{close}"));
            app.undo_editor(&context, false);
            assert_eq!(app.document().source(), "α🦀 words");
            app.undo_editor(&context, true);
            assert_eq!(app.document().source(), &format!("{open}α🦀 words{close}"));
        }
    }
}

#[test]
fn explorer_border_tracks_actual_search_focus_and_releases_it_to_another_widget() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let mut harness = Harness::builder()
        .with_size(Vec2::new(350.0, 600.0))
        .build_ui_state(
            |ui, state: &mut (String, bool, bool)| {
                let outside = ui.button("Outside explorer");
                if outside.clicked() {
                    outside.request_focus();
                }
                let response = theme::explorer_section_frame(ui.style()).show(ui, |ui| {
                    ui.label("Files");
                    ui.add(egui::TextEdit::singleline(&mut state.0).hint_text("Files search"));
                });
                state.1 = theme::focus_is_inside(ui.ctx(), response.response.rect);
                state.2 = outside.has_focus();
            },
            (String::new(), false, false),
        );
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .click();
    harness.run();
    assert!(harness.state().1);
    assert!(!harness.state().2);
    harness.get_by_label("Outside explorer").click();
    harness.run();
    assert!(!harness.state().1);
    assert!(harness.state().2);
}

#[test]
fn hunk_navigation_separates_keyboard_and_popup_and_discards_stale_pending_popups() {
    use super::git_actions::HunkNavigation;
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    let path = directory.path().join("hunks.txt");
    let source = (0..180)
        .map(|line| format!("Line {line}\n"))
        .collect::<String>();
    app.document_mut().replace_loaded_unprojected(
        source.clone(),
        path.clone(),
        DocumentKind::Text,
        None,
    );
    app.git_editor = crate::git::editor::GitEditorState::document_fixture(
        directory.path(),
        &path,
        &source,
        app.document().key(),
    );
    app.git_editor.open_chunk(0, &path);
    let chunk = app.git_editor.chunk.clone().unwrap();
    app.open_app_popup(AppPopup::GitChunk {
        anchor: Pos2::ZERO,
        chunk,
    });
    app.navigate_hunk(&context, false, HunkNavigation::Editor);
    assert!(app.app_popup.is_none());
    assert!(app.pending_hunk_popup.is_none());
    assert!(app.git_editor.chunk.is_none());
    assert!(matches!(
        app.pending_editor_selection,
        Some(EditorSelection::Focus(_))
    ));

    app.git_editor.open_chunk(0, &path);
    app.navigate_hunk(&context, false, HunkNavigation::Popup);
    assert!(
        app.app_popup.is_none(),
        "wait for destination editor geometry"
    );
    assert!(app.pending_hunk_popup.is_some());
    app.pending_editor_selection = None;
    app.last_editor_caret = Some(EditorCaretState {
        key: app.document().key(),
        char_index: 49,
        rect: Rect::from_min_size(Pos2::new(30.0, 40.0), Vec2::new(1.0, 18.0)),
    });
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0));
    app.finish_hunk_navigation(&context, viewport);
    assert!(
        app.app_popup.is_none(),
        "wait a settled frame after scrolling"
    );
    app.finish_hunk_navigation(&context, viewport);
    let Some(AppPopup::GitChunk { anchor, chunk }) = &app.app_popup else {
        panic!("missing destination popup")
    };
    assert_eq!(*anchor, Pos2::new(30.0, 58.0));
    assert_eq!(chunk.hunk.changes[0].lines.start, 7);
    app.close_document_diff();
    app.git_editor.open_chunk(0, &path);
    app.navigate_hunk(&context, false, HunkNavigation::Popup);
    app.document_mut()
        .edit(CCursorRange::default(), |source| source.push('x'));
    app.finish_hunk_navigation(&context, viewport);
    assert!(app.app_popup.is_none());
    assert!(app.pending_hunk_popup.is_none());
}

#[test]
fn hunk_popup_waits_for_real_editor_scroll_in_a_long_document() {
    use super::git_actions::HunkNavigation;
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    let path = directory.path().join("hunks.txt");
    let source = "A line of text.\n".repeat(180);
    app.document_mut().replace_loaded_unprojected(
        source.clone(),
        path.clone(),
        DocumentKind::Text,
        None,
    );
    app.git_editor = crate::git::editor::GitEditorState::document_fixture(
        directory.path(),
        &path,
        &source,
        app.document().key(),
    );
    app.git_editor.hunks[1].changes[0].lines = 85..86;
    app.git_editor.hunks[2].changes[0].lines = 165..165;
    let mut time = 0.0;
    let mut frame = |app: &mut EditorApp| {
        time += 0.016;
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 350.0))),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| app.show_editor(ui),
            )
            .drop_without_applying_deltas();
    };
    frame(&mut app);
    app.git_editor.open_chunk(0, &path);
    for expected in [85, 165, 2] {
        app.navigate_hunk(&context, false, HunkNavigation::Popup);
        frame(&mut app);
        assert!(app.pending_hunk_popup.is_some());
        frame(&mut app);
        let Some(AppPopup::GitChunk { anchor, chunk }) = &app.app_popup else {
            panic!("destination popup not opened")
        };
        assert_eq!(chunk.hunk.changes[0].lines.start, expected);
        let caret = app.last_editor_caret.unwrap();
        assert_eq!(caret.char_index, expected * "A line of text.\n".len());
        assert_eq!(*anchor, caret.rect.left_bottom());
        assert!(
            anchor.y > 20.0 && anchor.y < 330.0,
            "offscreen anchor: {anchor:?}"
        );
        // Close the docked comparison explicitly; dismissing a temporary menu
        // must leave that comparison alive.
        let chunk = chunk.clone();
        app.close_document_diff();
        app.git_editor.chunk = Some(chunk);
    }
}

#[test]
fn math_context_conversion_choices_follow_document_language() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    // Typst offers the other form as one direct row: no parent, no flyout.
    let source = "$α + x$";
    let target = crate::math_conversion::Target::at(source, 3, DocumentKind::Typst).unwrap();
    let expected = EditorMenuAction::ConvertMath(target.clone(), "Display math".into());
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 650.0))
        .build_ui_state(
            move |ui, action| {
                show_editor_context_menu_ui(
                    ui,
                    EditorContextMenuOptions {
                        diagnostic_fix: None,
                        can_undo: false,
                        can_redo: false,
                        has_selection: false,
                        can_format: true,
                        can_sync_preview: false,
                        link: None,
                        table: None,
                        math: Some(&target),
                        liquid_selection: None,
                        refactor: None,
                    },
                    &ShortcutBindings::current_defaults(),
                    action,
                );
            },
            None::<EditorMenuAction>,
        );
    harness.run();
    assert!(harness.query_by_label("Convert to… ›").is_none());
    harness
        .get_by_label_contains("Convert to display math")
        .click();
    harness.run();
    assert_eq!(harness.state(), &Some(expected));
    // TeX keeps the choice flyout: choices stay hidden until the pointer
    // reaches the parent row.
    let source = "\\[α + x\\]";
    let target = crate::math_conversion::Target::at(source, 3, DocumentKind::Tex).unwrap();
    let expected = EditorMenuAction::ConvertMath(target.clone(), "align*".into());
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 650.0))
        .build_ui_state(
            move |ui, action| {
                show_editor_context_menu_ui(
                    ui,
                    EditorContextMenuOptions {
                        diagnostic_fix: None,
                        can_undo: false,
                        can_redo: false,
                        has_selection: false,
                        can_format: true,
                        can_sync_preview: false,
                        link: None,
                        table: None,
                        math: Some(&target),
                        liquid_selection: None,
                        refactor: None,
                    },
                    &ShortcutBindings::current_defaults(),
                    action,
                );
            },
            None::<EditorMenuAction>,
        );
    harness.run();
    assert!(harness.query_by_label_contains("align*").is_none());
    harness.get_by_label("Convert to… ›").hover();
    harness.run();
    harness.get_by_label_contains("align*").click();
    harness.run();
    assert_eq!(harness.state(), &Some(expected));
}

#[test]
fn math_conversion_is_undoable_and_rejects_a_changed_formula() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    app.snapshot_scene = None;
    let source = "Before $ α + x $ after.";
    app.document_mut().replace_loaded_unprojected(
        source.into(),
        directory.path().join("formula.typ"),
        DocumentKind::Typst,
        None,
    );
    context
        .run_ui(egui::RawInput::default(), |ui| app.show_editor(ui))
        .drop_without_applying_deltas();
    let target = crate::math_conversion::Target::at(source, 12, DocumentKind::Typst)
        .unwrap()
        .bind_document(app.document().key());
    app.pending_app_popup_action = Some(AppPopupAction::Editor(EditorMenuAction::ConvertMath(
        target.clone(),
        "Inline math".into(),
    )));
    app.execute_pending_app_popup_action(&context, None);
    assert_eq!(app.document().source(), "Before $α + x$ after.");
    app.undo_editor(&context, false);
    assert_eq!(app.document().source(), &source);
    app.document_mut().edit(CCursorRange::default(), |source| {
        *source = "Before $ β + x $ after.".into()
    });
    app.pending_app_popup_action = Some(AppPopupAction::Editor(EditorMenuAction::ConvertMath(
        target,
        "Inline math".into(),
    )));
    app.execute_pending_app_popup_action(&context, None);
    assert_eq!(app.document().source(), "Before $ β + x $ after.");
    assert!(
        app.notice
            .as_ref()
            .unwrap()
            .message
            .contains("formula changed")
    );
}

#[test]
fn escaping_docked_diff_preserves_resizable_code_panel_width() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    let path = directory.path().join("main.typ");
    let source = (0..180).map(|i| format!("line {i}\n")).collect::<String>();
    app.document_mut().replace_loaded_unprojected(
        source.clone(),
        path.clone(),
        DocumentKind::Typst,
        None,
    );
    app.settings.sticky_context_rows = false;
    app.git_editor = crate::git::editor::GitEditorState::document_fixture(
        directory.path(),
        &path,
        &source,
        app.document().key(),
    );
    let frame = |app: &mut EditorApp, events| {
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 600.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::Panel::left("editor")
                        .resizable(true)
                        .default_size(600.0)
                        .min_size(100.0)
                        .max_size(800.0)
                        .show(ui, |ui| app.show_editor(ui));
                    egui::CentralPanel::default().show(ui, |ui| {
                        ui.label("Preview");
                    });
                },
            )
            .textures_delta
            .clear();
        egui::PanelState::load(&context, egui::Id::new("editor"))
            .unwrap()
            .size()
            .x
    };
    for _ in 0..3 {
        frame(&mut app, vec![]);
    }
    app.git_editor.open_chunk(0, &path);
    app.open_app_popup(AppPopup::GitChunk {
        anchor: Pos2::ZERO,
        chunk: app.git_editor.chunk.clone().unwrap(),
    });
    let width = frame(&mut app, vec![]);
    assert!(width > 500.0);
    let escaped = frame(
        &mut app,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(app.app_popup.is_none());
    assert_eq!(escaped, width, "Escape collapsed the code panel");
    assert_eq!(frame(&mut app, vec![]), width);
    assert_eq!(app.document().source(), &source);
}

#[test]
fn native_preview_focus_retires_previous_editor_and_explorer_keyboard_owners() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
    let editor = source_editor_id(&context);
    context.memory_mut(|m| m.request_focus(editor));
    app.explorer
        .set_focused_section(Some(ExplorerSection::Files));
    app.claim_native_preview_keyboard(&context);
    assert!(context.memory(|m| m.focused()).is_none());
    assert!(app.explorer.focused_section().is_none());
    // A query field in the root viewport is also retired, not just source.
    context.memory_mut(|m| m.request_focus(egui::Id::new("old-find")));
    app.claim_native_preview_keyboard(&context);
    assert!(context.memory(|m| m.focused()).is_none());
}

#[test]
fn wrapped_resize_discards_unaligned_pass_and_keeps_caret_screen_position() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
    app.settings.sticky_context_rows = false;
    let source = (0..100)
        .map(|i| {
            format!(
                "line {i}: alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu\n"
            )
        })
        .collect::<String>();
    app.document_mut().replace_unprojected_untitled(&source);
    let at = source
        .lines()
        .take(40)
        .map(|l| l.chars().count() + 1)
        .sum::<usize>();
    app.pending_editor_selection = Some(EditorSelection::Focus(at..at));
    let render = |app: &mut EditorApp, width| {
        let before = context.cumulative_pass_nr();
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 420.0))),
                    time: Some(context.cumulative_frame_nr() as f64 * 0.25),
                    ..Default::default()
                },
                |ui| app.show_editor(ui),
            )
            .textures_delta
            .clear();
        context.cumulative_pass_nr() - before
    };
    for _ in 0..4 {
        render(&mut app, 700.0);
    }
    let before = app.last_editor_caret.unwrap().rect.center().y;
    let passes = render(&mut app, 360.0);
    assert!(
        passes >= 2,
        "unaligned resize was presented without a correction pass"
    );
    let after = app.last_editor_caret.unwrap().rect.center().y;
    assert!(
        (before - after).abs() < 1.0,
        "caret moved: {before} -> {after}"
    );
    assert_eq!(
        render(&mut app, 360.0),
        1,
        "settled view continued discarding passes"
    );
}

#[test]
fn opening_and_closing_a_menu_keeps_the_docked_document_diff() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
    app.document_diff = Some(crate::git::editor::document_diff::DocumentDiff::new(
        "old\n".into(),
        "new\n",
    ));
    app.open_app_popup(AppPopup::File { anchor: Pos2::ZERO });
    assert!(app.document_diff.is_some());
    app.close_app_popup();
    assert!(app.document_diff.is_some());
    app.request_settings(SettingsDestination::Current);
    assert!(app.document_diff.is_some());
    app.set_settings_visible(true);
    assert!(app.document_diff.is_some());
    app.close_document_diff();
    assert!(app.document_diff.is_none());
}

#[test]
fn editor_panel_state_is_isolated_per_viewport() {
    let context = egui::Context::default();
    // The editor panel shares one egui context across document windows, so
    // its id must carry the viewport like the explorer's. A global id lets
    // one window's divider adjustment move another window's preview divider
    // through the shared panel state.
    assert_eq!(
        editor_panel_id(&context),
        crate::child_view::viewport_scoped_id(&context, "editor")
    );
    let scoped = editor_panel_id(&context);
    let other_viewport = egui::Id::new((egui::ViewportId::ROOT, "other-window"));
    assert_ne!(scoped, egui::Id::new("editor"));
    assert_ne!(scoped, other_viewport);
    // State stored under the scoped id round-trips, while the legacy global
    // id stays empty: windows cannot see each other's widths.
    context.data_mut(|data| {
        data.insert_persisted(
            scoped,
            egui::PanelState {
                outer_rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(431.0, 600.0)),
            },
        );
    });
    assert_eq!(
        egui::PanelState::load(&context, scoped).unwrap().size().x,
        431.0
    );
    assert!(egui::PanelState::load(&context, egui::Id::new("editor")).is_none());
}

#[test]
#[ignore = "opt-in optimized active/idle resize presentation measurement"]
fn measure_resize_presentation() {
    use std::{num::NonZeroUsize, time::Instant};
    for maximum_passes in [1, 2] {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        context.global_style_mut(|s| s.scroll_animation = egui::style::ScrollAnimation::none());
        context
            .options_mut(|options| options.max_passes = NonZeroUsize::new(maximum_passes).unwrap());
        app.settings.sticky_context_rows = false;
        let source = (0..100)
            .map(|i| {
                format!(
                    "line {i}: alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu\n"
                )
            })
            .collect::<String>();
        app.document_mut().replace_unprojected_untitled(&source);
        let at = source
            .lines()
            .take(40)
            .map(|l| l.chars().count() + 1)
            .sum::<usize>();
        app.pending_editor_selection = Some(EditorSelection::Focus(at..at));
        let render = |app: &mut EditorApp, width| {
            let before = context.cumulative_pass_nr();
            context
                .run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 420.0))),
                        ..Default::default()
                    },
                    |ui| app.show_editor(ui),
                )
                .textures_delta
                .clear();
            context.cumulative_pass_nr() - before
        };
        for _ in 0..20 {
            render(&mut app, 700.0);
        }
        let start = Instant::now();
        let mut passes = 0;
        let mut maximum_jump = 0.0_f32;
        for i in 0..40 {
            let before = app.last_editor_caret.unwrap().rect.center().y;
            passes += render(&mut app, if i % 2 == 0 { 360.0 } else { 700.0 });
            maximum_jump =
                maximum_jump.max((before - app.last_editor_caret.unwrap().rect.center().y).abs());
        }
        let active = start.elapsed();
        let start = Instant::now();
        let mut idle_passes = 0;
        for _ in 0..100 {
            idle_passes += render(&mut app, 700.0);
        }
        println!(
            "resize_presentation profile=release fixture=100-lines theme=default-test-style warmup=20 widths=700,360 height=420 max_passes={maximum_passes} active_40_ms={} active_passes={passes} maximum_caret_jump={maximum_jump} idle_100_ms={} idle_passes={idle_passes}",
            active.as_secs_f64() * 1000.0,
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
}

/// Opt-in typing/scroll frame cost probe: commits one character per frame
/// through the real editor (highlighting, folding, completion, diagnostics
/// plumbing included), then scrolls with wheel events. Reports medians, not
/// assertions; compare like-for-like binaries on a quiet machine.
#[test]
#[ignore = "opt-in editor typing/scroll frame cost probe"]
fn editor_typing_frame_cost_probe() {
    use std::time::Instant;
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    crate::theme::configure_test_fonts(&context);
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    app.snapshot_scene = None;
    // Representative Typst source: headings, prose, inline math, lists.
    // TIPTOPTYP_PROBE_LINES scales the fixture (default 2000): a tiny
    // document isolates per-frame fixed costs from per-byte scaling.
    let lines: usize = std::env::var("TIPTOPTYP_PROBE_LINES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(2_000);
    let body = (0..lines)
        .map(|n| {
            format!(
                "= Section {n}\nProse with *strong* and $x_{n} + y$ inline math.\n- item one\n- item two\n\n"
            )
        })
        .collect::<String>();
    app.document_mut().replace_unprojected_untitled(&body);
    let frame = |app: &mut EditorApp, events: Vec<egui::Event>| {
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0))),
                events,
                ..Default::default()
            },
            |ui| app.show_editor(ui),
        );
        output.textures_delta.clear();
        let shapes = std::mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();
        shapes
    };
    // Tessellating the frame's shapes measures paint-prep CPU (mesh
    // generation); GPU upload and compositing are not included.
    let tessellate = |shapes: Vec<egui::epaint::ClippedShape>| {
        let started = Instant::now();
        let _ = context.tessellate(shapes, 1.0);
        started.elapsed().as_secs_f64() * 1_000.0
    };
    frame(&mut app, Vec::new());
    let middle = body.chars().count() / 2;
    app.store_editor_cursor(
        &context,
        CCursorRange::two(CCursor::new(middle), CCursor::new(middle)),
    );
    let editor_id = source_editor_id(&context);
    context.memory_mut(|memory| memory.request_focus(editor_id));
    frame(&mut app, Vec::new());
    if std::env::var("TIPTOPTYP_PROBE_NO_RAINBOW").is_ok() {
        app.settings.rainbow_brackets.enabled = false;
    }
    if std::env::var("TIPTOPTYP_PROBE_NO_GUIDES").is_ok() {
        app.settings.indentation_guides = false;
    }
    // TIPTOPTYP_PROBE_REPEAT stretches the run for native sampling.
    let repeat: usize = std::env::var("TIPTOPTYP_PROBE_REPEAT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    let mut typing = Vec::with_capacity(60 * repeat);
    let mut typing_tess = Vec::with_capacity(60 * repeat);
    for n in 0..60 * repeat {
        let started = Instant::now();
        let shapes = frame(
            &mut app,
            vec![egui::Event::Text(if n % 2 == 0 {
                "x".into()
            } else {
                "y".into()
            })],
        );
        typing.push(started.elapsed().as_secs_f64() * 1_000.0);
        typing_tess.push(tessellate(shapes));
    }
    typing.sort_by(|a, b| a.total_cmp(b));
    typing_tess.sort_by(|a, b| a.total_cmp(b));
    let center = Pos2::new(450.0, 350.0);
    let mut scroll = Vec::with_capacity(60);
    let mut scroll_tess = Vec::with_capacity(60);
    for _ in 0..60 {
        let started = Instant::now();
        let shapes = frame(
            &mut app,
            vec![
                egui::Event::PointerMoved(center),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::Vec2::new(0.0, -3.0),
                    modifiers: egui::Modifiers::default(),
                    phase: egui::TouchPhase::Move,
                },
            ],
        );
        scroll.push(started.elapsed().as_secs_f64() * 1_000.0);
        scroll_tess.push(tessellate(shapes));
    }
    scroll.sort_by(|a, b| a.total_cmp(b));
    scroll_tess.sort_by(|a, b| a.total_cmp(b));
    let median = |samples: &[f64]| samples[samples.len() / 2];
    let p95 = |samples: &[f64]| samples[samples.len() * 95 / 100];
    println!(
        "editor_frames fixture_bytes={} frames={} typing_total_ms={:.1} typing_median_ms={:.3} typing_p95_ms={:.3} typing_tess_median_ms={:.3} scroll_total_ms={:.1} scroll_median_ms={:.3} scroll_p95_ms={:.3} scroll_tess_median_ms={:.3}",
        body.len(),
        typing.len(),
        typing.iter().sum::<f64>(),
        median(&typing),
        p95(&typing),
        median(&typing_tess),
        scroll.iter().sum::<f64>(),
        median(&scroll),
        p95(&scroll),
        median(&scroll_tess),
    );
    if std::env::var("TIPTOPTYP_PROBE_MICRO").is_ok() {
        // Per-revision cost of individual subsystems: one edit per sample so
        // revision-keyed caches genuinely rebuild, as on real keystrokes.
        fn micro(
            app: &mut EditorApp,
            median: impl Fn(&[f64]) -> f64,
            label: &str,
            mut work: impl FnMut(&mut EditorApp),
        ) {
            let mut samples = Vec::with_capacity(30);
            for n in 0..30 {
                app.document_mut().edit(CCursorRange::default(), |source| {
                    source.push(if n % 2 == 0 { 'x' } else { 'y' })
                });
                let started = Instant::now();
                work(app);
                samples.push(started.elapsed().as_secs_f64() * 1_000.0);
            }
            samples.sort_by(|a, b| a.total_cmp(b));
            println!("micro {label} median_ms={:.3}", median(&samples));
        }
        micro(&mut app, median, "prepare_source", |app: &mut EditorApp| {
            app.prepare_editor_source_data();
        });
        micro(&mut app, median, "highlight", |app: &mut EditorApp| {
            let source = app.document().source().to_owned();
            let _ = app
                .highlighter
                .highlight(&source, false, &app.generic_highlighter);
        });
        micro(&mut app, median, "completion", |app: &mut EditorApp| {
            app.request_editor_completion(middle, Rect::NOTHING, false);
        });
    }
}

/// Matched CPU probe for editing beside an idle, sparsely updated or fully
/// redrawn terminal. VT parsing and fixture publication occur before timing;
/// UI construction and tessellation use the actual editor and terminal views.
#[test]
#[ignore = "opt-in editor and terminal frame cost probe"]
fn editor_terminal_frame_cost_probe() {
    use std::{fmt::Write as _, time::Instant};

    #[derive(Default)]
    struct Samples {
        frame: Vec<f64>,
        editor: Vec<f64>,
        terminal: Vec<f64>,
        tessellation: Vec<f64>,
        shapes: Vec<usize>,
        vertices: Vec<usize>,
    }
    fn percentile(values: &[f64], percent: usize) -> f64 {
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        sorted[(sorted.len() - 1) * percent / 100]
    }
    fn redraw(cols: usize, rows: usize, revision: usize, sparse: bool) -> Vec<u8> {
        let mut output = String::from("\x1b[?25l");
        let updated = if sparse {
            rows / 2..rows / 2 + 1
        } else {
            0..rows
        };
        let letters = b" Thinking about the next response; checking sources and updating tasks. ";
        for row in updated {
            write!(
                output,
                "\x1b[{};1H\x1b[38;5;{}m\x1b[48;5;{}m",
                row + 1,
                33 + (row + revision) % 6,
                234 + (row % 3),
            )
            .unwrap();
            for col in 0..cols {
                output.push(char::from(letters[(col + row + revision) % letters.len()]));
            }
        }
        output.push_str("\x1b[0m");
        output.into_bytes()
    }

    let lines: usize = std::env::var("TIPTOPTYP_PROBE_LINES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(200);
    let frames: usize = std::env::var("TIPTOPTYP_PROBE_FRAMES")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|value| *value > 0)
        .unwrap_or(120);
    let body = (0..lines)
        .map(|n| format!("= Section {n}\nProse with *strong* and $x_{n} + y$ inline math.\n- item one\n- item two\n\n"))
        .collect::<String>();
    for workload in [
        "code-only",
        "terminal-idle",
        "terminal-sparse",
        "terminal-full",
    ] {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        crate::theme::configure_test_fonts(&context);
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        // Retain the dormant fixture's Main scene: external services,
        // native previews and autosave are outside this CPU-only workload.
        assert!(!app.lifecycle.allows_document_work());
        app.document_mut().replace_unprojected_untitled(&body);
        let shown = workload != "code-only";
        if shown {
            app.bottom_panel.select(PanelTab::Terminal);
            app.terminal
                .replace_with_fixture_panes(&[b"\x1b[?1049h"], directory.path());
        }
        let frame = |app: &mut EditorApp, events, logical_frame: usize| {
            let mut editor_ms = 0.0;
            let mut terminal_ms = 0.0;
            let started = Instant::now();
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                    time: Some(logical_frame as f64 / 60.0),
                    events,
                    ..Default::default()
                },
                |ui| {
                    // Preserve the same editor geometry for the reference case.
                    egui::Panel::bottom("terminal-frame-probe")
                        .resizable(false)
                        .exact_size(300.0)
                        .show(ui, |ui| {
                            if shown {
                                let started = Instant::now();
                                app.show_bottom_panel(ui);
                                terminal_ms += started.elapsed().as_secs_f64() * 1000.0;
                            }
                        });
                    let started = Instant::now();
                    app.show_editor(ui);
                    editor_ms += started.elapsed().as_secs_f64() * 1000.0;
                },
            );
            let frame_ms = started.elapsed().as_secs_f64() * 1000.0;
            output.textures_delta.clear();
            let shapes = std::mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();
            (frame_ms, editor_ms, terminal_ms, shapes)
        };
        frame(&mut app, Vec::new(), 0);
        let (cols, rows) = if shown {
            app.terminal.fixture_size_for_test()
        } else {
            (0, 0)
        };
        if shown {
            app.terminal
                .feed_fixture_for_test(&redraw(cols, rows, 0, false));
        }
        let middle = body.chars().count() / 2;
        app.store_editor_cursor(&context, CCursorRange::one(CCursor::new(middle)));
        // Resolve the viewport-scoped ID before acquiring egui memory:
        // resolving it inside the closure re-enters the Context lock.
        let editor_id = source_editor_id(&context);
        context.memory_mut(|memory| memory.request_focus(editor_id));
        let mut samples = Samples::default();
        for n in 0..frames + 20 {
            if workload == "terminal-sparse" || workload == "terminal-full" {
                // Both grids are published before timing, so the comparison
                // measures UI/render work rather than fixture VT parsing.
                app.terminal.feed_fixture_for_test(&redraw(
                    cols,
                    rows,
                    n + 1,
                    workload == "terminal-sparse",
                ));
            }
            let (frame_ms, editor_ms, terminal_ms, shapes) = frame(
                &mut app,
                vec![egui::Event::Text(if n % 2 == 0 { "x" } else { "y" }.into())],
                n + 1,
            );
            let shape_count = shapes.len();
            let started = Instant::now();
            let primitives = context.tessellate(shapes, 1.0);
            let tessellation_ms = started.elapsed().as_secs_f64() * 1000.0;
            let vertices = primitives
                .iter()
                .map(|primitive| match &primitive.primitive {
                    egui::epaint::Primitive::Mesh(mesh) => mesh.vertices.len(),
                    egui::epaint::Primitive::Callback(_) => 0,
                })
                .sum();
            if n >= 20 {
                samples.frame.push(frame_ms);
                samples.editor.push(editor_ms);
                samples.terminal.push(terminal_ms);
                samples.tessellation.push(tessellation_ms);
                samples.shapes.push(shape_count);
                samples.vertices.push(vertices);
            }
        }
        assert_eq!(
            app.document().source().chars().count(),
            body.chars().count() + frames + 20
        );
        assert!(context.memory(|memory| memory.has_focus(editor_id)));
        println!(
            "editor_terminal workload={workload} fixture_bytes={} viewport=1280x800 terminal_height=300 terminal_cols={cols} terminal_rows={rows} theme=default-test-style scale=1 warmup=20 frames={frames} frame_p50_ms={:.3} frame_p95_ms={:.3} editor_p50_ms={:.3} terminal_p50_ms={:.3} terminal_p95_ms={:.3} tessellation_p50_ms={:.3} tessellation_p95_ms={:.3} shapes_mean={:.1} vertices_mean={:.1}",
            body.len(),
            percentile(&samples.frame, 50),
            percentile(&samples.frame, 95),
            percentile(&samples.editor, 50),
            percentile(&samples.terminal, 50),
            percentile(&samples.terminal, 95),
            percentile(&samples.tessellation, 50),
            percentile(&samples.tessellation, 95),
            samples.shapes.iter().sum::<usize>() as f64 / frames as f64,
            samples.vertices.iter().sum::<usize>() as f64 / frames as f64,
        );
    }
}

#[test]
fn focusing_source_retires_explorer_search_routing() {
    use crate::git::editor::document_diff::DocumentDiff;
    for docked in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        app.document_mut()
            .replace_unprojected_untitled("Body $x$.\n");
        if docked {
            app.document_diff = Some(DocumentDiff::new("Body $y$.\n".into(), "Body $x$.\n"));
        }
        let mut queries = app.explorer.queries().clone();
        queries[ExplorerSection::Tags.index()] = "lemma".into();
        app.explorer.set_queries(queries);
        app.explorer
            .set_focused_section(Some(ExplorerSection::Tags));
        app.explorer.focus_section_search(ExplorerSection::Tags);
        app.execute_app_command(AppCommand::Code, &context, None);
        assert!(app.explorer.panel_visible());
        assert!(app.explorer.focused_section().is_none());
        assert!(app.explorer.take_focus_request().is_none());
        assert_eq!(app.explorer.query(ExplorerSection::Tags), "lemma");
        assert_eq!(app.explorer.active_search(), Some(ExplorerSection::Tags));
        let editor = source_editor_id(&context);
        assert!(context.memory(|memory| memory.has_focus(editor)));
        app.execute_app_command(AppCommand::Find, &context, None);
        assert!(
            app.find_bar.visible,
            "source Find was stolen by Explorer (docked={docked})"
        );
        assert_eq!(app.document().source(), "Body $x$.\n");
        assert_eq!(app.document_diff.is_some(), docked);
    }
}

#[test]
fn native_preview_only_reserves_explorer_resize_edge() {
    let available = Rect::from_min_max(Pos2::new(320.0, 68.0), Pos2::new(1400.0, 884.0));
    for split in [false, true] {
        for explorer in [false, true] {
            for bottom in [false, true] {
                let (left_grip, bottom_grip) =
                    panel_handles::native_preview_grips(split, explorer, bottom, false);
                let content =
                    native_preview_content_rect(available, available, left_grip, bottom_grip);
                let clearance = if split || explorer { 4.0 } else { 0.0 };
                assert_eq!(
                    content.left(),
                    available.left() + clearance,
                    "native preview covers its neighboring resize edge (split={split})"
                );
                assert_eq!(
                    content.bottom(),
                    available.bottom() - if bottom { 4.0 } else { 0.0 }
                );
                assert!(available.contains_rect(content));
            }
        }
    }
}

#[test]
fn native_preview_popout_ignores_document_dividers() {
    let available = Rect::from_min_max(Pos2::new(0.0, 40.0), Pos2::new(800.0, 700.0));
    for split in [false, true] {
        for explorer in [false, true] {
            for bottom in [false, true] {
                let (left_grip, bottom_grip) =
                    panel_handles::native_preview_grips(split, explorer, bottom, true);
                assert_eq!(
                    native_preview_content_rect(available, available, left_grip, bottom_grip),
                    available,
                    "popout inherited the document window's divider clearances"
                );
            }
        }
    }
}

#[test]
fn native_preview_asset_layout_reserves_only_its_visible_resize_edge() {
    use workspace_view::ContentView;
    let available = Rect::from_min_max(Pos2::new(600.0, 68.0), Pos2::new(1400.0, 884.0));
    for kind in [DocumentKind::Image, DocumentKind::Pdf] {
        for mode in [ViewMode::Code, ViewMode::Preview, ViewMode::Split] {
            let view = workspace_view::content_view(false, kind, true, mode, false);
            assert_eq!(
                view,
                match mode {
                    ViewMode::Code => ContentView::Asset,
                    ViewMode::Split => ContentView::SplitAsset,
                    ViewMode::Preview => ContentView::Preview,
                }
            );
            let split = matches!(view, ContentView::SplitSource | ContentView::SplitAsset);
            let (left_grip, bottom_grip) =
                panel_handles::native_preview_grips(split, false, false, false);
            let content = native_preview_content_rect(available, available, left_grip, bottom_grip);
            assert_eq!(
                content.left(),
                available.left() + if split { 4.0 } else { 0.0 }
            );
            assert_eq!(content.bottom(), available.bottom());
        }
    }
}

#[test]
fn focused_table_child_keeps_edit_commands_and_find_out_of_the_source() {
    for native in [true, false] {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        let source = "#table(columns: 1, [Cell])";
        app.document_mut().replace_unprojected_untitled(source);
        app.begin_table_target(TableTarget::at(source, 2, DocumentKind::Typst).unwrap());
        let key = app.document().key();
        let child = scoped_child_viewport_id(&context, "tiptoptyp-table-editor");
        let field = egui::Id::new("focused-table-child-draft");
        let mut draft = "draft table".to_owned();
        let raw = |viewport_id, events| {
            let mut input = egui::RawInput {
                viewport_id,
                events,
                ..Default::default()
            };
            input
                .viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .focused = Some(false);
            let info = input.viewports.entry(child).or_default();
            info.parent = Some(egui::ViewportId::ROOT);
            info.focused = Some(true);
            input
        };
        let paint = |app: &mut EditorApp, draft: &mut String, events| {
            context.run_ui(raw(child, events), |ui| {
                let bindings = app.settings.effective_shortcuts();
                let _physical = prepare_child_widget_edit_events(ui.ctx(), &bindings, false);
                let _queued = crate::child_view::begin_queued_edit_events(
                    ui.ctx(),
                    &mut app.table_edit_events,
                );
                ui.ctx().memory_mut(|memory| memory.request_focus(field));
                ui.add(egui::TextEdit::singleline(draft).id(field));
            })
        };
        paint(&mut app, &mut draft, Vec::new()).drop_without_applying_deltas();
        for command in [
            AppCommand::SelectAll,
            AppCommand::Undo,
            AppCommand::Copy,
            AppCommand::Find,
            AppCommand::FindReplace,
        ] {
            if command == AppCommand::Copy {
                // Undo restores text, not a promise of a selected range.
                // Select the draft explicitly before testing clipboard output.
                if native {
                    app.queued_native_menu_commands.push(AppCommand::SelectAll);
                } else {
                    paint(
                        &mut app,
                        &mut draft,
                        vec![egui::Event::Key {
                            key: egui::Key::A,
                            physical_key: Some(egui::Key::A),
                            pressed: true,
                            repeat: false,
                            modifiers: Modifiers::COMMAND,
                        }],
                    )
                    .drop_without_applying_deltas();
                }
            }
            if native {
                app.queued_native_menu_commands.push(command);
            } else {
                let shortcut = app
                    .settings
                    .effective_shortcuts()
                    .egui(command_spec(command).shortcut_action)
                    .unwrap();
                paint(
                    &mut app,
                    &mut draft,
                    vec![egui::Event::Key {
                        key: shortcut.logical_key,
                        physical_key: Some(shortcut.logical_key),
                        pressed: true,
                        repeat: false,
                        modifiers: shortcut.modifiers,
                    }],
                )
                .drop_without_applying_deltas();
            }
            context
                .run_ui(raw(egui::ViewportId::ROOT, Vec::new()), |ui| {
                    let source_id = source_editor_id(ui.ctx());
                    ui.ctx()
                        .memory_mut(|memory| memory.request_focus(source_id));
                    app.handle_shortcuts(ui.ctx(), None);
                    app.process_native_menu_commands(ui.ctx(), None);
                })
                .drop_without_applying_deltas();
            let output = paint(&mut app, &mut draft, Vec::new());
            if command == AppCommand::Copy && native {
                assert!(output.platform_output.commands.iter().any(|command| {
                    matches!(command, egui::OutputCommand::CopyText(text) if text == "draft table")
                }));
            }
            output.drop_without_applying_deltas();
            if command == AppCommand::SelectAll {
                paint(
                    &mut app,
                    &mut draft,
                    vec![egui::Event::Text("edited draft".into())],
                )
                .drop_without_applying_deltas();
                assert_eq!(draft, "edited draft", "{native}");
            }
            if command == AppCommand::Undo {
                assert_eq!(draft, "draft table", "{native}");
            }
            assert_eq!(app.document().key(), key, "{native} {command:?}");
            assert_eq!(app.document().source(), source);
            assert!(!app.find_bar.visible, "{native} {command:?}");
        }
        assert!(app.table_edit_events.is_empty());
        assert!(app.table_editor.is_some());
    }
}

#[test]
fn cmd_w_in_table_child_cancels_its_draft_without_closing_a_document() {
    for native in [true, false] {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        let source = "#table(columns: 1, [Cell])";
        app.document_mut().replace_unprojected_untitled(source);
        app.begin_table_target(TableTarget::at(source, 2, DocumentKind::Typst).unwrap());
        let key = app.document().key();
        let tabs = app.tabs.len();
        let child = scoped_child_viewport_id(&context, "tiptoptyp-table-editor");
        let mut input = egui::RawInput::default();
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .focused = Some(false);
        input.viewports.entry(child).or_default().focused = Some(true);
        if native {
            app.queued_native_menu_commands.push(AppCommand::CloseTab);
        } else {
            let shortcut = app
                .settings
                .effective_shortcuts()
                .egui(ShortcutAction::CloseTab)
                .unwrap();
            input.events.push(egui::Event::Key {
                key: shortcut.logical_key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: shortcut.modifiers,
            });
        }
        context
            .run_ui(input, |ui| {
                if !native {
                    let events = ui
                        .ctx()
                        .input_mut(|input| std::mem::take(&mut input.events));
                    ui.ctx()
                        .input_mut_for(child, |input| input.events.extend(events));
                }
                if native {
                    app.process_native_menu_commands(ui.ctx(), None);
                } else {
                    app.handle_shortcuts(ui.ctx(), None);
                }
            })
            .drop_without_applying_deltas();
        assert!(app.table_editor.is_none(), "{native}");
        assert!(app.table_edit_events.is_empty());
        assert_eq!(app.document().key(), key);
        assert_eq!(app.tabs.len(), tabs);
    }
}

#[test]
fn saving_snippet_changes_retires_open_completions_and_disabled_entries_stay_unavailable() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
    app.document_mut().replace_unprojected_untitled("demo");
    app.settings.snippet_presets.clear();
    app.settings.snippets = vec![crate::snippets::Snippet {
        prefix: "demo".into(),
        description: "A test field".into(),
        language: crate::snippets::Language::Typst,
        body: "{{1:x}}{{0}}".into(),
        scope: crate::snippets::Scope::Anywhere,
        line_start: false,
        enabled: true,
        placeholder_open: "{{".into(),
        placeholder_close: "}}".into(),
    }];
    app.request_editor_completion(4, Rect::ZERO, true);
    assert!(app.editor_completion.is_some());
    let mut disabled = app.settings.clone();
    disabled.snippets[0].enabled = false;
    app.apply_shared_settings(disabled, &context);
    assert!(app.editor_completion.is_none());
    assert!(app.activity.completion.is_none());
    app.receive_editor_completions(
        EditorCompletionResponse {
            generation: Generation(7),
            uri: "file:///fixture.typ".into(),
            version: revision_as_i32(app.document().revision()),
            request_token: 42,
            is_incomplete: false,
            items: vec![completion_item("demo")],
        },
        &context,
    );
    assert!(
        app.editor_completion.is_none(),
        "late server results cannot restore a retired popup"
    );
    app.request_editor_completion(4, Rect::ZERO, true);
    assert!(app.editor_completion.is_none());
    let mut enabled = app.settings.clone();
    enabled.snippets[0].enabled = true;
    app.apply_shared_settings(enabled, &context);
    app.request_editor_completion(4, Rect::ZERO, true);
    assert!(app.editor_completion.is_some());
    assert_eq!(app.document().source(), "demo");
}

#[test]
fn server_completion_batches_keep_local_snippets_and_their_display_coordinates() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
    app.document_mut().replace_unprojected_untitled("#f");
    let snippets = vec![crate::snippets::Snippet {
        prefix: "fn".into(),
        description: "Function".into(),
        language: crate::snippets::Language::Typst,
        enabled: true,
        placeholder_open: "{{".into(),
        placeholder_close: "}}".into(),
        body: "let {{1:name}}() = {{{0}}}".into(),
        scope: crate::snippets::Scope::Code,
        line_start: false,
    }];
    let local = crate::snippets::items(&snippets, DocumentKind::Typst, "#f", 2).unwrap();
    let generation = Generation(7);
    let uri = "file:///fixture.typ".to_owned();
    let version = revision_as_i32(app.document().revision());
    app.tinymist_sync
        .fixture_session(generation, Some(uri.clone()), None);
    let canonical = "different canonical prefix\n#f";
    app.editor_completion = Some(EditorCompletionState {
        key: app.document().key(),
        provenance: CompletionProvenance::Server {
            generation,
            uri: uri.clone(),
            request_token: 41,
        },
        version,
        cursor: 2,
        source_cursor: canonical.chars().count(),
        anchor: Rect::ZERO,
        explicit: true,
        is_incomplete: false,
        selected: 0,
        items: local.clone(),
        all_items: local,
        source: canonical.into(),
    });
    app.receive_editor_completions(
        EditorCompletionResponse {
            generation,
            uri: uri.clone(),
            version,
            request_token: 40,
            is_incomplete: false,
            items: vec![completion_item("filter")],
        },
        &context,
    );
    assert_eq!(
        app.editor_completion.as_ref().unwrap().items.len(),
        1,
        "stale replies cannot replace local candidates"
    );
    app.receive_editor_completions(
        EditorCompletionResponse {
            generation,
            uri,
            version,
            request_token: 41,
            is_incomplete: false,
            items: vec![completion_item("filter")],
        },
        &context,
    );
    let state = app.editor_completion.as_ref().unwrap();
    assert_eq!(state.items.len(), 2);
    assert!(state.items.iter().any(|item| item.label == "filter"));
    let snippet = state
        .items
        .iter()
        .position(|item| item.label == "fn")
        .unwrap();
    app.apply_editor_completion(snippet, &context);
    assert_eq!(app.document().source(), "#let name() = {}");
    assert_eq!(app.snippet_session.as_ref().unwrap().selection(), 5..9);
    app.undo_editor(&context, false);
    assert_eq!(app.document().source(), "#f");
}

#[test]
fn projected_application_snippet_language_follows_the_displayed_tex_island() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.document_mut().replace_unprojected_untitled("");
    let mut settings = app.settings.clone();
    settings.mitex_auto_enable = true;
    app.apply_shared_settings(settings, &context);
    assert!(app.document().config().is_some());
    app.document_mut().edit(CCursorRange::default(), |source| {
        *source = "$ frac $".into()
    });
    app.request_editor_completion(6, Rect::ZERO, true);
    let completion = app.editor_completion.as_ref().unwrap();
    assert!(completion.provenance.is_local());
    let index = completion
        .items
        .iter()
        .position(|item| {
            item.origin == crate::lsp::protocol::CompletionOrigin::Snippet && item.label == "frac"
        })
        .unwrap();
    let body = crate::completion_edit::expand_lsp_snippet(&completion.items[index].insert_text)
        .unwrap()
        .text;
    assert_eq!(
        body, r"\frac{a}{b}",
        "projected dollar math displays TeX and needs TeX snippets"
    );
    app.apply_editor_completion(index, &context);
    assert_eq!(app.document().source(), r"$ \frac{a}{b} $");
    assert_eq!(app.snippet_session.as_ref().unwrap().selection(), 8..9);
    app.undo_editor(&context, false);
    assert_eq!(app.document().source(), "$ frac $");
    app.document_mut()
        .edit(CCursorRange::default(), |source| *source = "dm".into());
    app.request_editor_completion(2, Rect::ZERO, true);
    let completion = app.editor_completion.as_ref().unwrap();
    let item = completion
        .items
        .iter()
        .find(|item| {
            item.origin == crate::lsp::protocol::CompletionOrigin::Snippet && item.label == "dm"
        })
        .unwrap();
    let body = crate::completion_edit::expand_lsp_snippet(&item.insert_text)
        .unwrap()
        .text;
    assert!(
        body.starts_with("$\n"),
        "ordinary markup keeps Typst display-math templates"
    );
}
#[test]
fn settings_persistence_errors_are_recorded_once_across_save_and_ui_updates() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    app.status_log.clear();
    app.notice = None;
    app.recorded_notice = None;
    app.report_settings_persistence_error("Settings exceed 2 MB".into());
    app.record_notice_transition();
    app.report_settings_persistence_error("Settings exceed 2 MB".into());
    app.record_notice_transition();
    assert_eq!(app.status_log.len(), 1);
    assert_eq!(app.status_log[0].kind, NoticeKind::Error);
    assert_eq!(app.recorded_notice, app.notice);
}

fn assert_invalid_settings_publication_is_atomic(shared: bool) {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
    let live = app.settings.clone();
    let mut pending = live.clone();
    pending.line_wrap = !live.line_wrap;
    app.queue_settings(pending.clone(), &context);
    let generation = app.tinymist.current_generation();
    let mut invalid = pending.clone();
    invalid.tinymist_configuration["formatterProseWrap"] = serde_json::json!(false);
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if shared {
            app.apply_shared_settings(invalid, &context);
        } else {
            app.queue_settings(invalid, &context);
        }
    }))
    .expect_err("invalid settings must stop at their publication boundary");
    let message = failure
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| failure.downcast_ref::<&str>().copied())
        .expect("configuration failure must explain the invalid field");
    assert!(message.contains("formatterProseWrap"), "{message}");
    assert!(
        message.contains(if shared {
            "Invalid shared settings"
        } else {
            "Invalid settings publication"
        }),
        "{message}"
    );
    assert_eq!(
        app.settings, live,
        "live preferences changed before rejection"
    );
    assert_eq!(app.pending_settings.as_ref(), Some(&pending));
    assert_eq!(app.tinymist.current_generation(), generation);
}

#[test]
fn invalid_queued_settings_fail_before_mutating_live_or_pending_preferences() {
    assert_invalid_settings_publication_is_atomic(false);
}

#[test]
fn invalid_shared_settings_fail_before_mutating_live_or_pending_preferences() {
    assert_invalid_settings_publication_is_atomic(true);
}

#[test]
fn preview_to_source_defaults_to_click_but_never_steals_a_link() {
    let trigger = AppSettings::default().preview_source_trigger;
    assert!(source_preview_jump_gesture(
        trigger, true, false, false, false
    ));
    for trigger in SourcePreviewTrigger::ALL {
        assert!(!source_preview_jump_gesture(
            trigger, true, true, true, true
        ));
    }
    assert!(!source_preview_jump_gesture(
        SourcePreviewTrigger::Disabled,
        true,
        true,
        true,
        false
    ));
}
