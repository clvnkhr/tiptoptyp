use super::*;

#[test]
fn changing_the_pinned_preview_cannot_write_its_pdf_to_the_previous_entry_destination() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&context, root.path());
    let first = app.tabs.active_id().unwrap();
    app.select_preview_tab(first, &context);
    let destination = root.path().join("first.pdf");
    app.append_tab(&context);
    let second = app.tabs.active_id().unwrap();
    app.document_mut().replace_loaded_unprojected(
        "second".into(),
        root.path().join("second.typ"),
        DocumentKind::Typst,
        None,
    );
    app.activate_tab(first, &context);
    app.document_workflow.pending_export = Some(PendingExport {
        automatic_destination: false,
        path: destination.clone(),
        source: app.pdf_output_source(),
        intent: PdfWriteIntent::Compile,
        after_artifact_generation: None,
    });
    // The active document remains the same while the preview owner changes.
    app.select_preview_tab(second, &context);
    app.preview.accept_artifact(
        ArtifactKey::unversioned(app.preview_document_revision()),
        Arc::from(b"wrong document PDF".as_slice()),
    );
    app.complete_pending_export();
    assert!(
        !destination.exists(),
        "another preview must not overwrite the first PDF"
    );
    assert!(app.document_workflow.pending_export.is_none());
}

#[test]
fn a_pdf_receipt_and_queued_write_survive_switching_editor_tabs() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&context, root.path());
    app.lifecycle = DocumentLifecycle::Active;
    let first = app.tabs.active_id().unwrap();
    app.select_preview_tab(first, &context);
    let destination = root.path().join("first.pdf");
    let artifact = ArtifactKey::unversioned(app.preview_document_revision());
    let key = app.pdf_output_key();
    app.pdf_output_record_mut().pdf_output.saved(key, artifact);
    app.append_tab(&context);
    let second = app.tabs.active_id().unwrap();
    app.document_mut().replace_loaded_unprojected(
        "second".into(),
        root.path().join("second.typ"),
        DocumentKind::Typst,
        None,
    );
    assert_eq!(
        app.pdf_output_status(),
        super::super::pdf_output::PdfOutputStatus::Saved
    );
    app.document_workflow.pending_export = Some(PendingExport {
        automatic_destination: false,
        path: destination.clone(),
        source: app.pdf_output_source(),
        intent: PdfWriteIntent::Compile,
        after_artifact_generation: None,
    });
    app.activate_tab(first, &context);
    assert!(app.document_workflow.pending_export.is_some());
    assert!(
        app.compile_deadline.is_some(),
        "rebased pending work must be rebuilt"
    );
    app.preview.accept_artifact(
        ArtifactKey::unversioned(app.preview_document_revision()),
        crate::pdf::test_pdf().into(),
    );
    app.complete_pending_export();
    assert!(destination.exists());
    assert_eq!(
        app.pdf_output_status(),
        super::super::pdf_output::PdfOutputStatus::Saved
    );
    app.activate_tab(second, &context);
    assert_eq!(
        app.pdf_output_status(),
        super::super::pdf_output::PdfOutputStatus::Saved
    );
    app.select_preview_tab(second, &context);
    assert_eq!(
        app.pdf_output_status(),
        super::super::pdf_output::PdfOutputStatus::Unverified
    );
}

#[test]
fn first_source_after_pdf_becomes_preview_and_later_sources_preserve_it() {
    for extension in ["typ", "tex", "md"] {
        let context = egui::Context::default();
        let root = tempfile::tempdir().unwrap();
        let mut app = fixture(&context, root.path());
        app.lifecycle = DocumentLifecycle::Active;
        app.preview = PreviewController::new(false, PreviewPreference::Pdfium);
        let pdf = root.path().join("first.pdf");
        fs::write(&pdf, crate::pdf::test_pdf()).unwrap();
        assert!(app.load_path(pdf));
        let asset = app.tabs.active_id().unwrap();
        let source = root.path().join(format!("main.{extension}"));
        fs::write(&source, "source").unwrap();
        assert!(app.open_tab_path(source.clone(), &context));
        let entry = app.tabs.active_id().unwrap();
        assert_ne!(entry, asset);
        assert_eq!(app.tabs.preview_id(), Some(entry));
        assert_eq!(app.preview_document_path(), source.canonicalize().unwrap());
        assert!(app.current_is_preview_document());
        assert!(app.preview_language_support().build.is_some());
        assert!(app.compile_deadline.is_some());
        let other = root.path().join("other.typ");
        fs::write(&other, "other").unwrap();
        assert!(app.open_tab_path(other, &context));
        assert_eq!(app.tabs.preview_id(), Some(entry));
        app.activate_tab(asset, &context);
        app.activate_tab(entry, &context);
        assert_eq!(app.tabs.preview_id(), Some(entry));
    }
}

#[test]
fn markdown_preamble_changes_invalidate_the_pinned_build_without_rewriting_source() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&context, root.path());
    app.lifecycle = DocumentLifecycle::Active;
    app.preview = PreviewController::new(false, PreviewPreference::Interactive);
    let markdown = root.path().join("notes.markdown");
    let source = "# Notes\n\nInitial text\n";
    fs::write(&markdown, source).unwrap();
    assert!(app.open_tab_path(markdown.clone(), &context));
    let markdown_tab = app.tabs.active_id().unwrap();
    app.select_preview_tab(markdown_tab, &context);
    assert_eq!(app.document().kind(), DocumentKind::Markdown);
    assert_eq!(app.compile_button_label(), "Markdown");
    assert!(app.pdfium_preview_requested());
    assert!(!app.can_format_document());
    assert_eq!(app.preview_language_support().language_service, None);
    app.document_mut().edit(CCursorRange::default(), |text| {
        text.push_str("Unsaved edit")
    });
    app.mark_edited();
    assert_eq!(
        app.preview_document_source().unwrap().as_ref(),
        "# Notes\n\nInitial text\nUnsaved edit"
    );
    assert!(app.compile_deadline.is_some());

    let key = app.document().key();
    let artifact = ArtifactKey::unversioned(key.revision);
    app.preview
        .accept_artifact(artifact, crate::pdf::test_pdf().into());
    app.pdf_output_record_mut().pdf_output.saved(key, artifact);
    app.preview.status = PreviewStatus::Ready(Duration::ZERO);
    app.compile_deadline = None;
    let mut updated = app.settings.clone();
    updated.markdown_preamble = "#let render-markdown(body) = [Custom #body]".to_owned();
    app.apply_shared_settings(updated.clone(), &context);
    assert!(app.compile_deadline.is_some());
    assert!(app.preview.content.artifact_key().is_none());
    assert!(app.preview.content.pdf().is_some());
    assert_eq!(
        app.pdf_output_status(),
        super::super::pdf_output::PdfOutputStatus::Stale
    );
    assert_eq!(app.pdf_output_key(), key);
    assert_eq!(fs::read_to_string(markdown).unwrap(), source);
    let build = app.preview_language_support().build.unwrap();
    let crate::compiler::EngineConfig::Markdown { preamble, .. } =
        app.configured_build_engine(build)
    else {
        panic!("expected the Markdown engine");
    };
    assert_eq!(preamble.as_ref(), updated.markdown_preamble);
}

#[test]
fn new_unsaved_source_after_a_non_buildable_launch_becomes_the_preview() {
    for extension in ["txt", "pdf", "png"] {
        let context = egui::Context::default();
        let root = tempfile::tempdir().unwrap();
        let mut app = fixture(&context, root.path());
        app.snapshot_scene = None;
        app.lifecycle = DocumentLifecycle::Active;
        app.preview = PreviewController::new(false, PreviewPreference::Pdfium);
        let path = root.path().join(format!("journey.{extension}"));
        match extension {
            "pdf" => fs::write(&path, crate::pdf::test_pdf()).unwrap(),
            "png" => image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4]))
                .save(&path)
                .unwrap(),
            _ => fs::write(&path, "Plain launch document").unwrap(),
        }
        assert!(app.load_path(path));
        let original = app.tabs.active_id().unwrap();
        let original_source = app.document().source().clone();
        assert!(!app.source_preview_available());

        app.new_tab(&context);
        let source = app.tabs.active_id().unwrap();
        assert_ne!(source, original);
        assert_eq!(
            app.preview_document_source(),
            Ok("".into()),
            "{extension}: an unsaved preview must use its in-memory buffer"
        );
        assert_eq!(app.tabs.preview_id(), Some(source));
        assert!(app.current_is_preview_document());
        assert_eq!(app.preview_document_path(), app.untitled_tab_path(source));
        app.document_mut().edit(CCursorRange::default(), |text| {
            text.push_str("= Unsaved source\n")
        });
        app.mark_edited();
        assert_eq!(
            app.preview_document_source().unwrap().as_ref(),
            "= Unsaved source\n"
        );
        assert!(app.source_preview_available());
        assert!(app.compile_deadline.is_some());
        assert_eq!(
            app.document_for_tab(original).unwrap().source(),
            &original_source
        );
    }
}

#[test]
fn opening_tex_preserves_native_source_and_never_requests_typst_services() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&context, root.path());
    app.settings.mitex_auto_enable = true;
    let path = root.path().join("paper.tex");
    let source = "\\documentclass{article}\n$\\alpha$\n";
    fs::write(&path, source).unwrap();
    assert!(app.load_path(path));
    assert_eq!(app.document().kind(), DocumentKind::Tex);
    assert_eq!(app.document().source(), source);
    assert!(app.document().config().is_none());
    assert!(app.source_preview_available());
    assert!(!app.interactive_preview_requested());
    assert!(
        app.preview_language_support().build == Some(crate::language_support::BuildEngineKind::Tex)
    );
    app.settings.tex.build_enabled = false;
    assert!(!tinymist_language_features_ready(
        DocumentKind::Tex,
        true,
        true
    ));
    assert!(app.tinymist_sync.generation().is_none());
    app.document_mut()
        .edit(CCursorRange::default(), |text| text.push_str("% edit"));
    app.mark_edited();
    assert!(app.compile_deadline.is_none());
    app.request_compile();
    assert!(app.compiler.try_recv().is_none());
    assert!(app.document().is_dirty());
}

#[test]
fn a_plain_launch_rebinds_the_fallback_preview_to_the_first_opened_source() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
    app.snapshot_scene = None;
    let owner = app.document().key().owner;
    app.tabs = Tabs::new(
        false,
        DocumentSession::new(owner, "", DocumentKind::Typst),
        root.path().into(),
    );
    let source = root.path().join("main.typ");
    fs::write(&source, "= Opened source\n").unwrap();

    assert!(app.load_path(source.clone()));
    assert!(!app.tabs.uses_designated_preview());
    assert_eq!(app.preview_document_path(), source.canonicalize().unwrap());
    assert!(app.current_is_preview_document());
}

#[test]
fn a_tex_tab_can_be_edited_beside_a_designated_typst_preview() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&context, root.path());
    app.snapshot_scene = Some(UiSnapshotScene::Tabs);
    // Pin the CLI backend so the Typst preview label is platform-stable.
    app.settings.preview_preference = PreviewPreference::Pdfium;
    app.preview.set_requested_backend(PreviewPreference::Pdfium);
    let preview = app.tabs.active_id().unwrap();
    app.select_preview_tab(preview, &context);
    app.append_tab(&context);
    let tex = app.tabs.active_id().unwrap();
    app.document_mut().replace_loaded_unprojected(
        "$\\alpha$".to_owned(),
        root.path().join("paper.tex"),
        DocumentKind::Tex,
        None,
    );
    assert_eq!(app.preview_document_kind(), DocumentKind::Typst);
    assert_eq!(app.compile_button_label(), "Typst");
    assert_eq!(app.preview_document_source().unwrap().as_ref(), "first");
    assert!(app.source_preview_available());
    app.document_mut()
        .edit(CCursorRange::default(), |text| text.push('!'));
    app.mark_edited();
    assert!(
        app.compile_deadline.is_none(),
        "editing TeX must not rebuild an unrelated Typst entry"
    );
    assert_eq!(app.preview_document_source().unwrap().as_ref(), "first");
    assert!(crate::tinymist_sync::collect(app.document(), &root.path().join("paper.tex")).is_err());
    app.select_preview_tab(tex, &context);
    assert_eq!(app.tabs.preview_id(), Some(tex));
    assert_eq!(app.preview_document_kind(), DocumentKind::Tex);
    assert_eq!(app.compile_button_label(), "Tectonic");
    app.settings.tex.build_engine = crate::tex::settings::BuildEngine::XeLatex;
    app.activate_tab(preview, &context);
    assert_eq!(app.compile_button_label(), "XeLaTeX");
    app.activate_tab(tex, &context);
    assert_eq!(app.preview_document_revision(), app.document().revision());
    assert!(!app.interactive_preview_requested());
    assert!(
        app.preview_language_support().build == Some(crate::language_support::BuildEngineKind::Tex)
    );
}

#[test]
fn selecting_inactive_tex_preview_replaces_the_typst_artifact_and_uses_tex_revision() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&context, root.path());
    app.lifecycle = DocumentLifecycle::Active;
    app.preview = PreviewController::new(false, PreviewPreference::Interactive);
    let typst = app.tabs.active_id().unwrap();
    app.preview.accept_artifact(
        ArtifactKey::unversioned(app.document().revision()),
        Arc::from(b"old Typst PDF".as_slice()),
    );
    app.append_tab(&context);
    let tex = app.tabs.active_id().unwrap();
    app.document_mut().replace_loaded_unprojected(
        "\\documentclass{article}".into(),
        root.path().join("paper.tex"),
        DocumentKind::Tex,
        None,
    );
    app.document_mut()
        .edit(CCursorRange::default(), |source| source.push_str("\nHello"));
    let tex_revision = app.document().revision();
    app.activate_tab(typst, &context);
    assert_ne!(app.document().revision(), tex_revision);
    app.select_preview_tab(tex, &context);
    assert_eq!(app.preview_document_kind(), DocumentKind::Tex);
    assert_eq!(app.preview_document_revision(), tex_revision);
    assert!(app.preview.content.pdf().is_none());
    assert!(app.compile_deadline.is_some());
    assert!(app.pdfium_preview_requested());
    app.preview.accept_artifact(
        ArtifactKey::unversioned(tex_revision),
        Arc::from(b"new TeX PDF".as_slice()),
    );
    app.activate_tab(tex, &context);
    app.activate_tab(typst, &context);
    assert_eq!(
        app.preview.content.artifact_key().unwrap().revision,
        app.preview_document_revision()
    );
}

#[test]
fn native_drag_is_excluded_on_tab_hover_and_until_the_tab_gesture_ends() {
    let mut tabs = Tabs::default();
    tabs.tab_drag_rects.push(Rect::from_min_max(
        Pos2::new(100.0, 0.0),
        Pos2::new(250.0, 25.0),
    ));
    let tab = Some(Pos2::new(150.0, 12.0));
    let empty_toolbar = Some(Pos2::new(350.0, 12.0));
    assert!(
        tabs.claims_window_drag(tab, false),
        "suppress AppKit before mouse-down"
    );
    assert!(!tabs.claims_window_drag(empty_toolbar, false));
    tabs.tab_drag = TabDrag::Held {
        source: 0,
        grab: 0.0,
    };
    assert!(tabs.claims_window_drag(empty_toolbar, true));
    assert!(
        tabs.claims_window_drag(None, true),
        "leaving the viewport must not release a held drag"
    );
    assert!(!tabs.claims_window_drag(empty_toolbar, false));
    assert!(!tabs.claims_window_drag(None, false));
}

#[test]
fn tab_highlight_contains_both_controls_and_vector_icons_share_a_centerline() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let app = fixture(&context, root.path());
    context
        .run_ui(Default::default(), |ui| {
            let tab = tab_widget(ui, app.document(), true, true, 110.0);
            let preview = tab
                .preview
                .as_ref()
                .expect("Typst tabs have a preview control");
            for control in [&tab.title, preview, &tab.close] {
                assert!(tab.rect.contains_rect(control.rect));
            }
            let eye = tab_icon_rect(preview.rect, UiIcon::Eye);
            let close = tab_icon_rect(tab.close.rect, UiIcon::Close);
            assert_eq!(eye.center().y, close.center().y);
            let (lid, lashes) = closed_eye_icon_geometry(eye);
            assert!(((lid[0].y + lashes[1][1].y) * 0.5 - close.center().y).abs() < 0.001);
            assert!(preview.rect.contains_rect(eye));
            assert!(tab.close.rect.contains_rect(close));
            assert!(
                tab.rect.width() < 180.0,
                "tab must not absorb the remaining title bar"
            );
            assert!(tab.rect.height() < 40.0);
        })
        .drop_without_applying_deltas();
}

#[test]
fn non_typst_tabs_have_no_preview_eye_and_fixed_widths_are_stable() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&context, root.path());
    app.document_mut().replace_loaded_unprojected(
        "notes".into(),
        root.path().join("notes.md"),
        DocumentKind::Text,
        None,
    );
    context
        .run_ui(Default::default(), |ui| {
            let tab = tab_widget(ui, app.document(), true, false, 140.0);
            assert!(tab.preview.is_none());
            assert!(tab.rect.contains_rect(tab.title.rect));
            assert!(tab.rect.contains_rect(tab.close.rect));
            let typst_width = tab_title_width("short.typ", 700.0, true, true) + 40.0;
            let text_width = tab_title_width("notes.md", 700.0, true, false) + 20.0;
            assert_eq!(typst_width, FIXED_TAB_WIDTH);
            assert_eq!(text_width, FIXED_TAB_WIDTH);
        })
        .drop_without_applying_deltas();
}

#[test]
fn reordering_tabs_remaps_active_and_preview_without_changing_tab_identity() {
    let mut tabs = Tabs {
        order: vec![10, 20, 30, 40],
        active: Some(20),
        preview: PreviewOwnership::Automatic(40),
        ..Default::default()
    };

    assert!(tabs.reorder(1, 3));
    assert_eq!(tabs.ids().collect::<Vec<_>>(), vec![10, 30, 40, 20]);
    assert_eq!(tabs.active_id(), Some(20));
    assert_eq!(tabs.preview_id(), Some(40));

    assert!(tabs.reorder(2, 0));
    assert_eq!(tabs.ids().collect::<Vec<_>>(), vec![40, 10, 30, 20]);
    assert_eq!(tabs.active_id(), Some(20));
    assert_eq!(tabs.preview_id(), Some(40));
    assert!(!tabs.reorder(0, 0));
}

#[test]
fn stable_ids_resolve_the_same_documents_across_reorder() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    let first = app.tabs.active_id().unwrap();
    app.append_tab(&context);
    app.document_mut().replace_loaded_unprojected(
        "second".into(),
        root.path().join("second.typ"),
        DocumentKind::Typst,
        None,
    );
    let second = app.tabs.active_id().unwrap();

    assert!(app.tabs.reorder(0, 1));
    assert_eq!(app.tabs.ids().collect::<Vec<_>>(), vec![second, first]);
    assert_eq!(app.tabs.active_id(), Some(second));
    assert_eq!(app.tabs.preview_id(), Some(first));
    assert_eq!(app.document_for_tab(first).unwrap().source(), "first");
    assert_eq!(app.document_for_tab(second).unwrap().source(), "second");
}

#[test]
fn new_tabs_preserve_the_designated_preview_identity() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    app.lifecycle = DocumentLifecycle::Active;
    let first = app.tabs.active_id().unwrap();

    app.new_tab(&context);
    assert_eq!(app.tabs.preview_id(), Some(first));
    app.document_mut().replace_loaded_unprojected(
        "second".into(),
        root.path().join("second.typ"),
        DocumentKind::Typst,
        None,
    );
    let second = app.tabs.active_id().unwrap();
    app.select_preview_tab(second, &context);
    app.activate_tab(first, &context);

    app.new_tab(&context);
    assert_eq!(app.tabs.preview_id(), Some(second));
    assert_ne!(
        app.tabs.active_id(),
        Some(second),
        "new tab reused preview ID"
    );
    assert_eq!(
        app.tabs.ids().collect::<Vec<_>>(),
        vec![first, second, 2],
        "tab order or identity changed"
    );
    assert_eq!(app.document_for_tab(second).unwrap().source(), "second");
    assert_eq!(app.preview_document_source().unwrap().as_ref(), "second");
    assert_ne!(app.tabs.active_id(), app.tabs.preview_id());
}

#[test]
fn closing_a_non_preview_tab_preserves_automatic_and_explicit_single_tab_policies() {
    for explicit in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = fixture(&context, root.path());
        app.tabs.adopt_active_preview();
        let first = app.tabs.active_id().unwrap();
        if explicit {
            app.tabs.preview.pin(Some(first));
        }
        assert_eq!(app.tabs.uses_designated_preview(), explicit);
        app.append_tab(&context);
        assert_eq!(app.tabs.preview_id(), Some(first));
        assert!(app.tabs.uses_designated_preview());
        app.finish_close_tab(&context);
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tabs.preview_id(), Some(first));
        assert_eq!(app.tabs.uses_designated_preview(), explicit);
        let empty = app.tabs.empty_after();
        assert!(empty.is_empty());
        assert_eq!(empty.preview_id(), None);
        assert!(empty.uses_designated_preview());
    }
}

#[test]
fn a_tab_gesture_needs_an_owned_press_and_keeps_its_grab_when_the_pointer_leaves() {
    let mut drag = TabDrag::default();
    drag.press(4, None);
    assert_eq!(drag.source(), None);
    drag.press(4, Some(12.0));
    assert_eq!(drag.source(), Some(4));
    drag.press(4, None);
    assert_eq!(drag.grab(), 12.0);
    drag.press(5, None);
    assert_eq!(
        drag.source(),
        Some(4),
        "missing press geometry cannot transfer a live gesture"
    );
    drag = TabDrag::Idle;
    assert_eq!(drag.source(), None);
}

#[test]
fn new_tab_does_not_restart_or_schedule_the_pinned_preview() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    app.lifecycle = DocumentLifecycle::Active;
    app.tinymist_sync
        .fixture_session(crate::tinymist::Generation(42), None, None);
    app.preview.status = PreviewStatus::Ready(Duration::from_millis(123));
    app.compile_deadline = None;
    let preview = app.tabs.preview_id();
    app.new_tab(&context);
    assert_eq!(app.tabs.preview_id(), preview);
    assert_eq!(
        app.tinymist_sync.generation(),
        Some(crate::tinymist::Generation(42))
    );
    assert_eq!(
        app.preview.status,
        PreviewStatus::Ready(Duration::from_millis(123))
    );
    assert!(app.compile_deadline.is_none());
    assert_eq!(app.preview_document_source().unwrap().as_ref(), "first");
    assert!(
        app.tinymist_document_path().is_file(),
        "new unsaved tab retains a real LSP backing"
    );
}

#[test]
fn vector_tab_controls_remain_named_and_do_not_select_a_different_tab() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    app.append_tab(&context);
    app.tabs.adopt_active_preview();
    let mut harness = Harness::builder()
        .with_size(Vec2::new(700.0, 200.0))
        .build_ui_state(|ui, app: &mut EditorApp| app.show_tabs(ui, None), app);
    harness.run_steps(3);
    let active = harness.state().tabs.active_id();
    harness.get_by_label("Preview first.typ").click();
    harness.run_steps(3);
    assert_eq!(harness.state().tabs.preview_id(), Some(0));
    assert_eq!(harness.state().tabs.active_id(), active);
    harness.get_by_label("Close first.typ");
}

#[test]
fn tab_titles_can_be_dragged_to_reorder_tabs() {
    check_tab_drag(false, false);
    check_tab_drag(true, false);
    check_tab_drag(false, true);
    check_tab_drag(true, true);
}

fn check_tab_drag(release_with_move: bool, narrow: bool) {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    app.append_tab(&context);
    app.document_mut().replace_loaded_unprojected(
        "second".into(),
        root.path().join("second.typ"),
        DocumentKind::Typst,
        None,
    );
    app.append_tab(&context);
    app.document_mut().replace_loaded_unprojected(
        "third".into(),
        root.path().join("third.typ"),
        DocumentKind::Typst,
        None,
    );
    let mut harness = Harness::builder()
        .with_size(Vec2::new(if narrow { 1000.0 } else { 1800.0 }, 400.0))
        .build_ui_state(
            |ui, app: &mut EditorApp| {
                egui::Panel::top("toolbar")
                    .exact_size(METRICS.chrome.toolbar_height)
                    .show(ui, |ui| app.show_toolbar(ui, None));
            },
            app,
        );
    harness.run_steps(3);

    let first = harness
        .get_by_label(if narrow { "second.typ" } else { "first.typ" })
        .rect();
    let third = harness.get_by_label("third.typ").rect();
    let ids = harness.state().tabs.ids().collect::<Vec<_>>();
    let (start, end) = if narrow {
        (third.center(), first.left_center() + Vec2::new(2.0, 0.0))
    } else {
        (first.center(), third.right_center() + Vec2::new(12.0, 0.0))
    };
    assert!(
        harness
            .state()
            .tabs
            .tab_drag_rects
            .iter()
            .any(|rect| rect.contains(start)),
        "the test must press a visible tab"
    );
    let active_id = harness.state().tabs.active_id();
    let preview_id = harness.state().tabs.preview_id();
    if release_with_move {
        // Native backends can coalesce movement and a button event into one
        // frame; Harness::event normally gives every event its own frame.
        harness
            .input_mut()
            .events
            .push(egui::Event::PointerMoved(start));
    } else {
        harness.event(egui::Event::PointerMoved(start));
        harness.run_steps(1);
    }
    harness.event(egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(1);
    assert!(
        harness.state().tabs.tab_drag.source().is_some(),
        "tab must own the press"
    );
    if release_with_move {
        harness
            .input_mut()
            .events
            .push(egui::Event::PointerMoved(end));
    } else {
        for step in 1..=20 {
            harness.event(egui::Event::PointerMoved(
                start.lerp(end, step as f32 / 20.0),
            ));
            harness.run_steps(2);
            assert!(
                !harness.output().viewport_output.values().any(|viewport| {
                    viewport
                        .commands
                        .iter()
                        .any(|command| matches!(command, egui::ViewportCommand::StartDrag))
                }),
                "a tab gesture must not move the native window"
            );
        }
    }
    harness.event(egui::Event::PointerButton {
        pos: end,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(4);

    assert_eq!(
        harness.state().tabs.ids().collect::<Vec<_>>(),
        if narrow {
            vec![ids[0], ids[2], ids[1]]
        } else {
            vec![ids[1], ids[2], ids[0]]
        }
    );
    assert_eq!(harness.state().tabs.active_id(), active_id);
    assert_eq!(harness.state().tabs.preview_id(), preview_id);
    assert!(harness.state().tabs.tab_drag.source().is_none());
}

#[test]
fn last_tab_closes_to_an_empty_workspace_and_new_reuses_the_window() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    let old = app.document().key();
    let output = context.run_ui(Default::default(), |ui| app.finish_close_tab(ui.ctx()));
    assert!(!output.viewport_output.values().any(|v| {
        v.commands
            .iter()
            .any(|c| matches!(c, egui::ViewportCommand::Close))
    }));
    output.drop_without_applying_deltas();
    assert!(app.tabs.is_empty());
    assert_ne!(old, app.document().key());
    assert_eq!(app.workspace_root, root.path().canonicalize().unwrap());
    assert!(!app.is_dirty_for_close());
    assert!(!app.preview_visible());
    assert!(!app.source_preview_available());
    for _ in 0..20 {
        app.schedule_compile_now();
        app.schedule_project_index();
        app.tick_compile(&context);
        app.sync_preview_visibility();
    }
    assert!(app.compile_deadline.is_none());
    assert!(!app.project_index_deadline.is_pending());
    assert!(app.tinymist_sync.generation().is_none());
    assert!(app.native_command_enabled(AppCommand::New));
    assert!(app.native_command_enabled(AppCommand::Open));
    for command in [
        AppCommand::CloseTab,
        AppCommand::Save,
        AppCommand::Copy,
        AppCommand::Paste,
        AppCommand::Find,
    ] {
        assert!(!app.native_command_enabled(command));
    }
    app.new_tab(&context);
    assert_eq!(app.tabs.len(), 1);
    assert!(app.document().kind().is_typst());
    assert!(app.document().path().is_none());
}

#[test]
fn empty_workspace_open_failures_do_not_create_phantom_tabs() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    app.empty_workspace(&context);
    assert!(!app.open_tab_path(root.path().join("missing.typ"), &context));
    assert!(app.tabs.is_empty());
    let path = root.path().join("opened.typ");
    fs::write(&path, "= Opened").unwrap();
    assert!(app.open_tab_path(path.clone(), &context));
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(
        app.document().path().as_ref(),
        Some(&path.canonicalize().unwrap())
    );
}

#[test]
fn assets_keep_typst_output_and_reject_late_results_after_closing() {
    use crate::asset::{AssetResult, LoadedAsset};
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    app.snapshot_scene = None;
    app.preview.replace_asset(
        ArtifactKey::unversioned(app.document().revision()),
        Some(Arc::from(b"typst output".as_slice())),
        Vec::new(),
    );
    app.append_tab(&context);
    app.document_mut().replace_loaded_unprojected(
        String::new(),
        root.path().join("reference.pdf"),
        DocumentKind::Pdf,
        None,
    );
    app.clear_preview_for_document(true);
    let preview_key = app.preview.content.artifact_key();
    let token = app.asset_token;
    app.accept_asset_result(
        &context,
        AssetResult {
            token,
            output: Ok(LoadedAsset::Pdf {
                bytes: b"asset pdf".to_vec(),
            }),
        },
    );
    assert_eq!(
        app.preview.content.pdf().map(|pdf| pdf.as_ref()),
        Some(b"typst output".as_slice())
    );
    assert_eq!(app.preview.content.artifact_key(), preview_key);
    assert_eq!(
        app.asset_preview.content.pdf().map(|pdf| pdf.as_ref()),
        Some(b"asset pdf".as_slice())
    );
    app.apply_editor_location(Some(1), None);
    assert_eq!(app.pdfium_asset.requested_page(), Some(1));
    assert!(app.preview.requested_page.is_none());
    app.empty_workspace(&context);
    app.accept_asset_result(
        &context,
        AssetResult {
            token,
            output: Ok(LoadedAsset::Image(PreviewPage {
                size: [2, 2],
                rgba: vec![255; 16],
            })),
        },
    );
    assert!(app.asset_preview.content.pages().is_empty());
    assert!(app.preview.content.pages().is_empty());
}

#[test]
fn asset_panes_follow_layout_and_keep_the_asset_without_a_source_preview() {
    use workspace_view::{ContentView, content_view};
    for kind in [DocumentKind::Image, DocumentKind::Pdf] {
        for mode in [ViewMode::Code, ViewMode::Split, ViewMode::Preview] {
            assert_eq!(
                content_view(false, kind, true, mode, false),
                match mode {
                    ViewMode::Code => ContentView::Asset,
                    ViewMode::Split => ContentView::SplitAsset,
                    ViewMode::Preview => ContentView::Preview,
                }
            );
            assert_eq!(
                content_view(false, kind, false, mode, false),
                ContentView::Asset
            );
            assert_eq!(
                content_view(true, kind, true, mode, false),
                ContentView::Empty
            );
        }
    }
}

#[test]
fn empty_workspace_new_button_and_close_tab_workflow_are_reusable() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let app = fixture(&context, root.path());
    let mut harness = Harness::builder()
        .with_size(Vec2::new(700.0, 400.0))
        .build_ui_state(
            |ui, app: &mut EditorApp| {
                if app.tabs.is_empty() {
                    app.show_empty_workspace(ui, None);
                } else {
                    app.show_tabs(ui, None);
                }
                app.execute_pending_document_action(ui.ctx(), None);
            },
            app,
        );
    harness.run_steps(3);
    harness.get_by_label("Close first.typ").click();
    harness.run_steps(3);
    harness.get_by_label("No open tabs");
    assert!(harness.state().tabs.is_empty());
    harness.get_by_label("New document").click();
    harness.run_steps(3);
    assert_eq!(harness.state().tabs.len(), 1);
    assert!(harness.state().document().kind().is_typst());
}

#[test]
fn switching_requeues_a_revision_bound_raster_but_not_a_ready_interactive_preview() {
    assert!(switch_needs_compile(true, true, false, true));
    assert!(switch_needs_compile(true, true, true, true));
    assert!(switch_needs_compile(false, false, true, false));
    assert!(!switch_needs_compile(true, true, true, false));
    assert!(!switch_needs_compile(true, false, false, false));
}

fn fixture(context: &egui::Context, root: &Path) -> EditorApp {
    let mut app = EditorApp::dormant_for_tests(context, root.into());
    app.document_mut().replace_loaded_unprojected(
        "first".into(),
        root.join("first.typ"),
        DocumentKind::Typst,
        None,
    );
    app.document_mut().set_history_reset(false);
    app
}

#[test]
fn closing_the_last_file_reopens_an_empty_workspace() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let path = root.join("first.typ");
    fs::write(&path, "first").unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, &root);
    app.remember_open_document(&path);
    assert_eq!(remembered_document(&app.settings, &root), Some(path));
    app.finish_close_tab(&context);
    assert!(app.tabs.is_empty());
    assert_eq!(remembered_document(&app.settings, &root), None);
    assert_eq!(app.settings.last_opened_files[root.to_str().unwrap()], "");
}

#[test]
fn save_completion_follows_a_parked_tab_id_after_reorder_not_the_active_slot() {
    for install_new_close in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = fixture(&context, root.path());
        app.snapshot_scene = None;
        let path = root.path().join("first.typ");
        fs::write(&path, "first").unwrap();
        app.document_mut().replace_loaded_unprojected(
            "first".into(),
            path.clone(),
            DocumentKind::Typst,
            Some(fingerprint(b"first")),
        );
        app.document_mut()
            .edit(CCursorRange::default(), |source| source.push('!'));
        let saved_tab = app.tabs.active_id().unwrap();
        let (entered, ready) = std::sync::mpsc::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let locked_path = path.clone();
        let holder = std::thread::spawn(move || {
            crate::resource_lock::with_resource(&locked_path, || {
                entered.send(()).unwrap();
                let _ = wait.recv();
            })
        });
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        app.document_workflow
            .continue_after_save(PendingDocumentAction {
                action: DeferredDocumentAction::CloseTab,
                key: app.document().key(),
                allow_discard: false,
                description: "closing saved tab".into(),
            });
        assert!(app.save_to(path.clone(), &context));
        app.append_tab(&context);
        app.document_mut().replace_unprojected_untitled("other tab");
        let old_continuation = app.document_workflow.continuation_token();
        if install_new_close {
            app.document_workflow.cancel_continuation();
            app.document_workflow
                .continue_after_save(PendingDocumentAction {
                    action: DeferredDocumentAction::CloseWindow,
                    key: app.document().key(),
                    allow_discard: false,
                    description: "new active-tab close".into(),
                });
            assert_ne!(app.document_workflow.continuation_token(), old_continuation);
        }
        let expected_continuation = if install_new_close {
            app.document_workflow.continuation_token()
        } else {
            None
        };
        assert!(app.tabs.reorder(0, 1));
        release.send(()).unwrap();
        holder.join().unwrap();
        app.finish_save_for_test(&context);
        assert_eq!(fs::read_to_string(path).unwrap(), "first!");
        assert_eq!(app.document().source(), "other tab");
        assert!(!app.document_for_tab(saved_tab).unwrap().is_dirty());
        assert!(!app.formatting.saves_after_reply());
        assert_eq!(
            app.document_workflow.continuation_token(),
            expected_continuation
        );
        assert!(app.document_workflow.take_action().is_none());
    }
}

#[test]
fn parked_save_as_rebinds_its_workspace_and_tinymist_path() {
    let old_root = tempfile::tempdir().unwrap();
    let new_root = tempfile::tempdir().unwrap();
    fs::create_dir(new_root.path().join(".git")).unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, old_root.path());
    app.snapshot_scene = None;
    app.document_mut().replace_unprojected_untitled("draft");
    let saved_tab = app.tabs.active_id().unwrap();
    let path = new_root.path().join("saved.typ");
    let old_sync_path = app.untitled_tab_path(saved_tab);
    let (entered, ready) = std::sync::mpsc::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let locked_path = path.clone();
    let holder = std::thread::spawn(move || {
        crate::resource_lock::with_resource(&locked_path, || {
            entered.send(()).unwrap();
            let _ = wait.recv();
        })
    });
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(app.save_to(path.clone(), &context));
    app.append_tab(&context);
    app.tabs.adopt_active_preview();
    let active_workspace = app.workspace_root.clone();
    release.send(()).unwrap();
    holder.join().unwrap();
    app.finish_save_for_test(&context);

    assert_eq!(
        app.document_for_tab(saved_tab).unwrap().path().as_ref(),
        Some(&path)
    );
    assert_eq!(
        app.tab_workspace(saved_tab),
        Some(new_root.path().canonicalize().unwrap().as_path())
    );
    assert_eq!(app.workspace_root, active_workspace);
    assert!(!app.tinymist_sync.tab_backings.contains_key(&saved_tab));
    if let Ok(uri) = crate::tinymist::path_to_file_uri(&old_sync_path) {
        assert!(!app.tinymist_sync.is_uri_open(&uri));
    }
}

#[test]
fn close_window_shortcut_is_not_consumed_as_close_tab() {
    for (action, closes_window) in [
        (ShortcutAction::CloseWindow, true),
        (ShortcutAction::CloseTab, false),
    ] {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = fixture(&context, root.path());
        app.append_tab(&context);
        let shortcut = app.settings.effective_shortcuts().egui(action).unwrap();
        let mut output = context.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: shortcut.logical_key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: shortcut.modifiers,
                }],
                ..Default::default()
            },
            |ui| {
                app.handle_shortcuts(ui.ctx(), None);
                app.execute_pending_document_action(ui.ctx(), None);
            },
        );
        output.textures_delta.clear();
        assert_eq!(app.tabs.len(), if closes_window { 2 } else { 1 });
        assert_eq!(
            output.viewport_output.values().any(|viewport| {
                viewport
                    .commands
                    .iter()
                    .any(|command| matches!(command, egui::ViewportCommand::Close))
            }),
            closes_window
        );
    }
}

#[test]
fn close_tab_chord_targets_a_focused_child_window() {
    let context = egui::Context::default();
    let shortcuts = AppSettings::default().effective_shortcuts();
    let shortcut = shortcuts.egui(ShortcutAction::CloseTab).unwrap();
    for child in [false, true] {
        context
            .run_ui(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key: shortcut.logical_key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: shortcut.modifiers,
                    }],
                    ..Default::default()
                },
                |ui| {
                    assert_eq!(
                        ui.input_mut(|input| consume_window_close(input, &shortcuts, child)),
                        child
                    )
                },
            )
            .drop_without_applying_deltas();
    }
}

#[test]
fn tabs_preserve_unsaved_sources_undo_cursor_and_first_preview() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    let cursor = CCursorRange::one(CCursor::new(3));
    app.document_mut()
        .edit(cursor, |source| source.push_str(" edited"));
    app.store_editor_cursor(&context, cursor);
    let stale = app.document().key();
    let first = app.tabs.active_id().unwrap();
    app.append_tab(&context);
    app.document_mut().replace_loaded_unprojected(
        "second".into(),
        root.path().join("second.typ"),
        DocumentKind::Typst,
        None,
    );
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(
        app.preview_document_source().unwrap().as_ref(),
        "first edited"
    );
    let second = app.tabs.active_id().unwrap();
    app.activate_tab(first, &context);
    assert_eq!(app.document().source(), "first edited");
    assert!(app.is_dirty());
    assert_ne!(app.document().key(), stale);
    assert_eq!(app.editor_snapshot(&context).cursor.primary.index.0, 3);
    app.undo_editor(&context, false);
    assert_eq!(app.document().source(), "first");
    assert_eq!(
        app.pending_editor_selection,
        Some(EditorSelection::Focus(3..3))
    );
    app.undo_editor(&context, true);
    assert_eq!(app.document().source(), "first edited");
    assert!(context.memory(|m| m.has_focus(source_editor_id(&context))));
    assert_eq!(
        app.pending_editor_selection,
        Some(EditorSelection::History(3..3))
    );
    app.activate_tab(second, &context);
    assert_eq!(app.document().source(), "second");
    app.select_preview_tab(second, &context);
    app.activate_tab(first, &context);
    assert_eq!(app.preview_document_source().unwrap().as_ref(), "second");
    assert!(!app.current_is_preview_document());
}

#[test]
fn every_tab_record_keeps_its_document_state_across_switch_and_reorder() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    let first = app.tabs.active_id().unwrap();
    let first_deadline = Instant::now() + Duration::from_secs(5);
    app.set_active_autosave_deadline(Some(first_deadline));
    app.document_mut()
        .replace_unprojected_untitled("#let folded = {\n  1\n}\n");
    app.prepare_editor_source_data();
    let key = app.document().key();
    let source = app.editor_data.source_snapshot();
    let contexts = app.editor_data.context_regions();
    app.folding_mut().prepare(key, source, &contexts);
    assert!(!app.folding().regions.is_empty());
    app.folding_mut().collapse_all();

    app.append_tab(&context);
    let second = app.tabs.active_id().unwrap();
    let second_deadline = first_deadline + Duration::from_secs(1);
    app.set_active_autosave_deadline(Some(second_deadline));
    assert_eq!(app.tabs.records.len(), app.tabs.order.len());
    assert!(app.tabs.records.contains_key(&first));
    assert!(app.tabs.records.contains_key(&second));

    assert!(app.tabs.reorder(1, 0));
    app.activate_tab(first, &context);
    assert_eq!(app.active_autosave_deadline(), Some(first_deadline));
    assert!(app.folding().is_collapsed(0));
    app.activate_tab(second, &context);
    assert_eq!(app.active_autosave_deadline(), Some(second_deadline));
    assert!(app.folding().regions.is_empty());
    assert_eq!(app.tabs.records.len(), app.tabs.order.len());
}

#[test]
fn repeated_tab_switches_do_not_start_window_services() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    let first = app.tabs.active_id().unwrap();
    app.append_tab(&context);
    let second = app.tabs.active_id().unwrap();

    for _ in 0..20 {
        app.activate_tab(first, &context);
        app.activate_tab(second, &context);
    }

    assert!(app.tinymist_sync.generation().is_none());
    assert!(!app.project_index_job.is_running());
    assert!(!app.workspace_service.is_running());
    assert_eq!(app.tabs.records.len(), 2);
}

#[test]
#[ignore = "optimized local tab-switch and many-tab idle cost probe"]
fn tab_store_cost_probe() {
    use egui_kittest::Harness;
    use std::time::Instant;

    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    let first = app.tabs.active_id().unwrap();
    app.append_tab(&context);
    let second = app.tabs.active_id().unwrap();
    for _ in 0..5 {
        app.activate_tab(first, &context);
        app.activate_tab(second, &context);
    }
    let started = Instant::now();
    let (_, switch_bytes) = crate::test_allocations::allocated(|| {
        for _ in 0..1_000 {
            app.activate_tab(first, &context);
            app.activate_tab(second, &context);
        }
    });
    println!(
        "tab_switch,2000,{},{}",
        started.elapsed().as_nanos(),
        switch_bytes
    );

    for _ in 0..98 {
        app.append_tab(&context);
    }
    let mut harness = Harness::builder()
        .with_size(Vec2::new(1_200.0, 70.0))
        .build_ui_state(|ui, app: &mut EditorApp| app.show_tabs(ui, None), app);
    harness.run_steps(5);
    let started = Instant::now();
    let (_, idle_bytes) = crate::test_allocations::allocated(|| harness.run_steps(100));
    println!(
        "tab_idle_100,100,{},{}",
        started.elapsed().as_nanos(),
        idle_bytes
    );
    assert!(harness.state().tinymist_sync.generation().is_none());
}

#[test]
fn closing_checks_dirty_background_tabs_without_discarding_on_cancel() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    app.document_mut()
        .edit(CCursorRange::default(), |source| source.push('!'));
    app.append_tab(&context);
    assert!(!app.is_dirty());
    assert!(app.is_dirty_for_close());
    assert!(
        app.tabs.has_unsaved_changes(),
        "Git must also guard inactive unsaved tabs"
    );
    assert!(app.begin_process_close());
    let process_key = app.document_key();
    app.execute_pending_document_action(&context, None);
    assert_eq!(app.tabs.active_id(), Some(0));
    assert!(matches!(
        app.document_workflow.modal(),
        Some(AppModal::Unsaved { .. })
    ));
    assert_eq!(app.document_key(), process_key);
    assert_eq!(app.process_close_answer(), None);
    app.document_workflow.clear_modal();
    app.document_workflow.cancel_continuation();
    app.document_workflow.finish_dispatch();
    assert_eq!(app.process_close_answer(), Some(false));
    app.finish_process_close(false);
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.document().source(), "first!");
    assert!(app.tabs.approved.is_empty());
}

#[test]
fn closing_preview_tab_reselects_first_survivor_and_preserves_dirty_sibling() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    let first = app.tabs.active_id().unwrap();
    app.append_tab(&context);
    app.document_mut().replace_unprojected_untitled("second");
    app.document_mut()
        .edit(CCursorRange::default(), |source| source.push('!'));
    app.activate_tab(first, &context);
    app.finish_close_tab(&context);
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.tabs.preview_id(), app.tabs.active_id());
    assert_eq!(app.document().source(), "second!");
    assert!(app.is_dirty());
    assert_eq!(app.preview_document_source().unwrap().as_ref(), "second!");
}

#[test]
fn retiring_the_preview_skips_non_buildable_surviving_tabs() {
    for batch_close in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = fixture(&context, root.path());
        app.snapshot_scene = None;
        let closing = app.tabs.active_id().unwrap();
        app.select_preview_tab(closing, &context);
        app.append_tab(&context);
        let text = app.tabs.active_id().unwrap();
        app.document_mut().replace_loaded_unprojected(
            "notes".into(),
            root.path().join("notes.txt"),
            DocumentKind::Text,
            None,
        );
        app.append_tab(&context);
        let fallback = app.tabs.active_id().unwrap();
        app.document_mut().replace_loaded_unprojected(
            "# Preview".into(),
            root.path().join("fallback.md"),
            DocumentKind::Markdown,
            None,
        );
        app.activate_tab(closing, &context);

        if batch_close {
            app.close_workspace_tabs(&[closing], &context);
        } else {
            app.finish_close_tab(&context);
        }

        assert_eq!(app.tabs.active_id(), Some(text));
        assert_eq!(app.tabs.preview_id(), Some(fallback));
        assert_eq!(app.preview_document_kind(), DocumentKind::Markdown);
        assert!(app.source_preview_available());
        app.activate_tab(fallback, &context);
        app.finish_close_tab(&context);
        assert_eq!(app.tabs.preview_id(), None);
        assert!(!app.source_preview_available());
    }
}

#[test]
fn tab_buttons_select_preview_and_close_the_named_tab() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    app.append_tab(&context);
    app.document_mut().replace_loaded_unprojected(
        "second".into(),
        root.path().join("second.typ"),
        DocumentKind::Typst,
        None,
    );
    let mut harness = Harness::builder()
        .with_size(Vec2::new(700.0, 70.0))
        .build_ui_state(
            |ui, app: &mut EditorApp| {
                app.show_tabs(ui, None);
                app.execute_pending_document_action(ui.ctx(), None);
            },
            app,
        );
    harness.run_steps(3);
    harness.get_by_label("first.typ").click();
    harness.run_steps(3);
    assert_eq!(harness.state().tabs.active_id(), Some(0));
    harness.get_by_label("Preview second.typ").click();
    harness.run_steps(3);
    assert_eq!(harness.state().tabs.preview_id(), Some(1));
    assert_eq!(harness.state().tabs.active_id(), Some(0));
    harness.get_by_label("Close second.typ").click();
    harness.run_steps(3);
    assert_eq!(harness.state().tabs.len(), 1);
    assert_eq!(harness.state().document().source(), "first");
}

#[test]
fn idle_tab_strip_does_not_start_services_or_mutate_inactive_sources() {
    use egui_kittest::Harness;
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    for _ in 0..50 {
        app.append_tab(&context);
    }
    let keys: Vec<_> = app
        .tabs
        .records
        .values()
        .map(|tab| tab.document.key())
        .collect();
    let mut harness = Harness::builder()
        .with_size(Vec2::new(700.0, 70.0))
        .build_ui_state(|ui, app: &mut EditorApp| app.show_tabs(ui, None), app);
    harness.run_steps(10);
    assert!(harness.state().tinymist_sync.generation().is_none());
    assert!(!harness.state().project_index_job.is_running());
    assert!(!harness.state().workspace_service.is_running());
    assert_eq!(
        harness
            .state()
            .tabs
            .records
            .values()
            .map(|tab| tab.document.key())
            .collect::<Vec<_>>(),
        keys
    );
    assert!(harness.state().tabs.next_autosave.is_none());
}

#[test]
fn parked_autosave_checks_disk_and_never_overwrites_external_edits() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    app.snapshot_scene = None;
    app.settings.auto_save = true;
    let path = root.path().join("first.typ");
    fs::write(&path, "first").unwrap();
    app.document_mut().replace_loaded_unprojected(
        "first".into(),
        path.clone(),
        DocumentKind::Typst,
        Some(fingerprint(b"first")),
    );
    app.document_mut()
        .edit(CCursorRange::default(), |source| source.push('!'));
    app.set_active_autosave_deadline(Some(Instant::now()));
    app.append_tab(&context);
    app.tick_parked_autosave(&context);
    app.finish_save_for_test(&context);
    assert_eq!(fs::read_to_string(&path).unwrap(), "first!");
    assert!(!app.tabs.records[&0].document.is_dirty());
    let tab = app.tabs.records.get_mut(&0).unwrap();
    tab.document
        .edit(CCursorRange::default(), |source| source.push('?'));
    tab.autosave = Some(Instant::now());
    app.tabs.refresh_autosave();
    fs::write(&path, "external").unwrap();
    app.tick_parked_autosave(&context);
    app.finish_save_for_test(&context);
    assert_eq!(fs::read_to_string(path).unwrap(), "external");
    assert!(app.tabs.records[&0].document.is_dirty());
}

#[test]
fn all_dirty_tabs_must_be_approved_and_later_edits_revoke_window_close() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    app.document_mut()
        .edit(CCursorRange::default(), |source| source.push('!'));
    app.append_tab(&context);
    app.document_mut()
        .edit(CCursorRange::default(), |source| source.push('!'));
    assert!(app.begin_process_close());
    for _ in 0..2 {
        let Some(AppModal::Unsaved { mut pending, .. }) = app.document_workflow.take_modal() else {
            panic!("each dirty tab needs its own confirmation");
        };
        app.document_workflow.clear_modal();
        pending.allow_discard = true;
        app.document_workflow.queue_action(pending);
        app.execute_pending_document_action(&context, None);
    }
    assert_eq!(app.process_close_answer(), Some(true));
    let active = app.tabs.active_id().unwrap();
    app.tabs
        .records
        .iter_mut()
        .find(|(id, _)| **id != active)
        .map(|(_, tab)| tab)
        .unwrap()
        .document
        .edit(CCursorRange::default(), |source| source.push('?'));
    assert!(!app.close_accepted());
}

#[test]
fn opened_pdfs_default_to_pdfium_without_poppler_even_beside_a_typst_preview() {
    let root = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    let mut app = fixture(&context, root.path());
    app.snapshot_scene = None;
    assert_eq!(
        app.settings.preview_preference,
        PreviewPreference::InteractivePartial
    );
    app.preview = PreviewController::new(false, app.settings.preview_preference);
    app.preview.accept_artifact(
        ArtifactKey::unversioned(app.document().revision()),
        Arc::from(b"retained Typst PDF".as_slice()),
    );
    app.append_tab(&context);
    let path = root.path().join("reference.pdf");
    // Invalid PDF: success proves that PDFium owns parsing this asset.
    fs::write(&path, b"PDFium parses these bytes").unwrap();
    app.document_mut().replace_loaded_unprojected(
        String::new(),
        path.clone(),
        DocumentKind::Pdf,
        None,
    );
    app.clear_preview_for_document(true);
    assert!(app.pdfium_asset_requested());
    assert!(app.source_preview_available());
    // The dormant fixture has no sidecar. Model its normal startup state.
    app.preview.tinymist_state = ServiceState::Starting("Launching Tinymist".into());
    app.preview.webview_state = ServiceState::Starting("Waiting for preview".into());
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        assert!(
            !app.pdfium_preview_requested(),
            "the designated Typst pane still uses Tinymist"
        );
    }
    app.request_asset(path);
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.asset_preview.status == PreviewStatus::Compiling && Instant::now() < deadline {
        app.receive_asset_results(&context);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        app.asset_preview.content.pdf().map(|pdf| pdf.as_ref()),
        Some(b"PDFium parses these bytes".as_slice())
    );
    assert!(app.asset_preview.content.pages().is_empty());
    assert_eq!(
        app.preview.content.pdf().map(|pdf| pdf.as_ref()),
        Some(b"retained Typst PDF".as_slice())
    );
    app.settings.preview_preference = PreviewPreference::Pdfium;
    assert!(
        app.pdfium_asset_requested(),
        "Typst backend preferences do not change opened PDF tabs"
    );
}

#[test]
fn tex_formatting_is_one_unicode_safe_undoable_edit_and_rejects_stale_results() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&context, root.path());
    let source = "é😀 tail\n";
    let path = root.path().join("main.tex");
    app.document_mut().replace_loaded_unprojected(
        source.into(),
        path.clone(),
        DocumentKind::Tex,
        None,
    );
    let key = app.document().key();
    let settings = crate::tex::settings::TexSettings {
        texlab_enabled: false,
        lint: false,
        formatter: crate::tex::settings::Formatter::Disabled,
        ..Default::default()
    };
    app.tex_service.synchronize(
        crate::tex::Snapshot {
            generation: Generation(0),
            key,
            uri: url::Url::from_file_path(path).unwrap().into(),
            source: Arc::from(source),
            root: root.path().into(),
            tools: app.tex_tools.clone(),
            settings,
        },
        crate::worker::RepaintTarget::test(),
    );
    let identity = app.tex_service.identity().unwrap().clone();
    app.document_mut().set_history_reset(false);
    app.store_editor_cursor(
        &context,
        CCursorRange::one(CCursor::new(source.chars().count())),
    );
    let edit = LspTextEdit {
        range: LspRange {
            start: LspPosition::new(0, 4),
            end: LspPosition::new(0, 8),
        },
        new_text: "longer tail".into(),
    };
    app.formatting.request(key, formatting::Intent::Edit);
    app.receive_formatted_document(
        &context,
        Generation(identity.generation.0 + 1),
        &identity.uri,
        0,
        app.formatting.request_token().unwrap_or(0),
        vec![edit.clone()],
    );
    assert_eq!(
        app.document().source(),
        source,
        "previous provider cannot format this buffer"
    );
    app.receive_formatted_document(
        &context,
        identity.generation,
        &identity.uri,
        revision_as_i32(key.revision),
        app.formatting.request_token().unwrap_or(0),
        vec![edit.clone()],
    );
    assert_eq!(app.document().source(), "é😀 longer tail\n");
    assert_eq!(
        app.editor_snapshot(&context).cursor.primary.index.0,
        source.chars().count() + 7
    );
    let changed = app.document().key();
    app.formatting.request(key, formatting::Intent::Edit);
    app.receive_formatted_document(
        &context,
        identity.generation,
        &identity.uri,
        revision_as_i32(key.revision),
        app.formatting.request_token().unwrap_or(0),
        vec![edit],
    );
    assert_eq!(
        app.document().key(),
        changed,
        "late formatting cannot overwrite a newer edit"
    );
    app.document_mut()
        .history_step(false, CCursorRange::default())
        .unwrap();
    assert_eq!(app.document().source(), source);
}

#[test]
fn pinned_typst_diagnostics_do_not_replace_the_active_tex_providers() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&context, root.path());
    app.document_mut().replace_loaded_unprojected(
        "text".into(),
        root.path().join("main.tex"),
        DocumentKind::Tex,
        None,
    );
    app.tex_diagnostics[0] = vec![crate::diagnostics::Diagnostic {
        correction: None,
        provider: None,
        severity: crate::diagnostics::DiagnosticSeverity::Warning,
        source: DiagnosticSource::File(root.path().join("main.tex")),
        location: None,
        message: "TeX warning".into(),
        details: Vec::new(),
    }];
    app.receive_editor_diagnostics(
        "file:///preview.typ",
        None,
        vec![LspDiagnostic {
            range: LspRange {
                start: LspPosition::new(0, 0),
                end: LspPosition::new(0, 1),
            },
            severity: Some(LspDiagnosticSeverity::Error),
            code: None,
            source: Some("tinymist".into()),
            message: "Typst error".into(),
            raw: serde_json::Value::Null,
        }],
    );
    assert_eq!(app.preview.editor_diagnostics.len(), 2);
    assert!(
        app.preview
            .editor_diagnostics
            .iter()
            .any(|d| d.message == "TeX warning")
    );
    assert!(
        app.preview
            .editor_diagnostics
            .iter()
            .any(|d| d.message == "Typst error")
    );
    app.tex_diagnostics = Default::default();
    app.update_tex_diagnostics();
    assert_eq!(app.preview.editor_diagnostics.len(), 1);
    assert_eq!(app.preview.editor_diagnostics[0].message, "Typst error");
}

#[test]
fn tex_edit_keeps_previous_diagnostics_until_new_results_arrive() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&context, root.path());
    app.snapshot_scene = None;
    app.lifecycle = DocumentLifecycle::Active;
    app.settings.tex.build_enabled = false;
    app.settings.tex.texlab_enabled = true;
    app.tex_tools.texlab.program = root.path().join("unavailable-texlab");
    app.settings.tex.lint = false;
    app.settings.tex.formatter = crate::tex::settings::Formatter::Disabled;
    let path = root.path().join("main.tex");
    app.document_mut().replace_loaded_unprojected(
        "\\section{Introduction}\n".into(),
        path.clone(),
        DocumentKind::Tex,
        None,
    );
    app.sync_tex(&context);
    assert!(app.tex_service.identity().is_some());
    app.tex_diagnostics[0] = vec![crate::diagnostics::Diagnostic {
        correction: None,
        provider: Some("TexLab".into()),
        severity: crate::diagnostics::DiagnosticSeverity::Warning,
        source: DiagnosticSource::File(path),
        location: None,
        message: "Previous diagnostic".into(),
        details: Vec::new(),
    }];
    app.update_tex_diagnostics();
    app.document_mut().edit(CCursorRange::default(), |source| {
        source.push_str("new text\n")
    });
    app.mark_edited();
    app.sync_tex(&context);
    assert_eq!(app.tex_diagnostics[0][0].message, "Previous diagnostic");
    assert!(
        app.preview
            .editor_diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message == "Previous diagnostic")
    );
    app.settings.tex.texlab_configuration["texlab"]["hover"]["symbols"] =
        serde_json::json!("unicode");
    app.sync_tex(&context);
    assert_eq!(
        app.tex_diagnostics[0].len(),
        1,
        "reconfiguration retains stale results"
    );
    app.settings.tex.diagnostics = false;
    app.sync_tex(&context);
    assert!(
        app.tex_diagnostics[0].is_empty(),
        "explicitly disabling diagnostics retires them"
    );
}

#[test]
fn outside_source_tabs_keep_the_window_workspace_until_explicit_switch() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let outside = external.path().join("package.typ");
    fs::write(&outside, "= Package documentation\n").unwrap();
    let mut app = fixture(&context, &root);
    app.lifecycle = DocumentLifecycle::Active;
    let first = app.tabs.active_id().unwrap();
    assert!(app.open_tab_path(outside, &context));
    let second = app.tabs.active_id().unwrap();
    assert_eq!(app.workspace_root, root);
    app.activate_tab(first, &context);
    app.activate_tab(second, &context);
    assert_eq!(app.workspace_root, root);
    app.lifecycle = DocumentLifecycle::Dormant;
    let mut fonts_ready = false;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 400.0))
        .build_ui_state(
            move |ui, app: &mut EditorApp| {
                if !fonts_ready {
                    theme::configure_editor_fonts(
                        ui.ctx(),
                        Default::default(),
                        Default::default(),
                        false,
                        400,
                        400,
                        None,
                    );
                    fonts_ready = true;
                    return;
                }
                app.show_editor(ui);
            },
            app,
        );
    harness.run_steps(3);
    harness
        .get_by_label("Switch to this workspace root")
        .click();
    harness.run_steps(3);
    assert_eq!(
        harness.state().workspace_root,
        external.path().canonicalize().unwrap()
    );
    harness.state_mut().activate_tab(first, &context);
    assert_eq!(
        harness.state().workspace_root,
        external.path().canonicalize().unwrap()
    );
}

#[test]
fn switching_preview_entry_retires_previous_compiler_diagnostics() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&context, root.path());
    let typst = app.tabs.active_id().unwrap();
    app.append_tab(&context);
    let tex = app.tabs.active_id().unwrap();
    app.document_mut().replace_loaded_unprojected(
        "text".into(),
        root.path().join("main.tex"),
        DocumentKind::Tex,
        None,
    );
    app.select_preview_tab(tex, &context);
    app.preview.raw_diagnostics = "old Tectonic error".into();
    app.preview
        .diagnostics
        .push(crate::diagnostics::Diagnostic {
            correction: None,
            provider: Some("Tectonic".into()),
            severity: crate::diagnostics::DiagnosticSeverity::Error,
            source: DiagnosticSource::Main,
            location: None,
            message: "old TeX error".into(),
            details: vec![],
        });
    app.activate_tab(typst, &context);
    app.select_preview_tab(typst, &context);
    assert!(app.preview.diagnostics.is_empty());
    assert!(app.preview.raw_diagnostics.is_empty());
}

#[test]
fn tab_activation_retires_editor_providers_before_another_keypress() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&context, root.path());
    let typst = app.tabs.active_id().unwrap();
    app.append_tab(&context);
    app.document_mut().replace_loaded_unprojected(
        "text".into(),
        root.path().join("main.tex"),
        DocumentKind::Tex,
        None,
    );
    app.update_writing_checks(&context);
    let diagnostic = crate::diagnostics::Diagnostic {
        correction: None,
        provider: Some("Harper".into()),
        severity: crate::diagnostics::DiagnosticSeverity::Warning,
        source: DiagnosticSource::File(root.path().join("main.tex")),
        location: None,
        message: "old TeX warning".into(),
        details: vec![],
    };
    app.writing.diagnostics.push(diagnostic.clone());
    let mut tex_diagnostic = diagnostic.clone();
    tex_diagnostic.provider = Some("TexLab".into());
    app.tex_diagnostics[0].push(tex_diagnostic);
    let mut typst_diagnostic = diagnostic;
    typst_diagnostic.provider = Some("Tinymist".into());
    app.preview.tinymist_diagnostics.push(typst_diagnostic);
    app.update_tex_diagnostics();
    assert_eq!(app.preview.editor_diagnostics.len(), 3);
    app.activate_tab(typst, &context);
    assert!(app.preview.editor_diagnostics.is_empty());
    assert!(app.writing.diagnostics.is_empty());
    assert!(app.tex_diagnostics.iter().all(Vec::is_empty));
}

#[test]
fn tab_controls_follow_the_slide_and_the_strip_settles_without_idle_animation() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&context, root.path());
    app.append_tab(&context);
    app.document_mut().replace_loaded_unprojected(
        "second".into(),
        root.path().join("second.tex"),
        DocumentKind::Tex,
        None,
    );
    let mut harness = Harness::builder()
        .with_size(Vec2::new(800.0, 70.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(
            |ui, app: &mut EditorApp| {
                app.show_tabs(ui, None);
                app.execute_pending_document_action(ui.ctx(), None);
            },
            app,
        );
    harness.run_steps(5);
    let before = harness.get_by_label("first.typ").rect();
    let close_delta = harness.get_by_label("Close first.typ").rect().left() - before.left();
    let first = harness.state().tabs.id_at(0).unwrap();
    assert!(harness.state_mut().tabs.reorder(0, 1));
    harness.run_steps(1);
    assert_eq!(
        harness.get_by_label("first.typ").rect().left(),
        before.left(),
        "the first frame retains the old visual position"
    );
    harness.run_steps(2);
    let intermediate = harness.get_by_label("first.typ").rect();
    let destination = harness.state().tabs.tab_drag_rects[1];
    assert!(intermediate.left() > before.left() && intermediate.left() < destination.left());
    assert_eq!(
        harness.get_by_label("Close first.typ").rect().left() - intermediate.left(),
        close_delta,
        "the close hitbox follows the visible title"
    );
    harness.run_steps(12);
    assert!(
        harness
            .state()
            .tabs
            .tab_motion
            .values()
            .all(|motion| !motion.moving())
    );
    let settled = harness.get_by_label("first.typ").rect();
    harness.run_steps(6);
    assert_eq!(harness.get_by_label("first.typ").rect(), settled);
    harness.get_by_label("Close first.typ").click();
    harness.run_steps(4);
    assert!(!harness.state().tabs.ids().any(|id| id == first));
    assert_eq!(harness.state().document().name(), "second.tex");
}

#[test]
fn a_drag_within_the_same_slot_tracks_the_pointer_then_returns_on_release() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let app = fixture(&context, root.path());
    let mut harness = Harness::builder()
        .with_size(Vec2::new(600.0, 70.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, app: &mut EditorApp| app.show_tabs(ui, None), app);
    harness.run_steps(5);
    let before = harness.get_by_label("first.typ").rect();
    let start = before.center();
    let end = start + Vec2::new(30.0, 0.0);
    harness.event(egui::Event::PointerMoved(start));
    harness.event(egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(1);
    harness.event(egui::Event::PointerMoved(end));
    harness.run_steps(2);
    assert_eq!(
        harness.get_by_label("first.typ").rect().left(),
        before.left() + 30.0
    );
    assert_eq!(
        harness.get_by_label("Close first.typ").rect().center().y,
        before.center().y
    );
    harness.event(egui::Event::PointerButton {
        pos: end,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(2);
    assert!(
        harness
            .state()
            .tabs
            .tab_motion
            .values()
            .any(|motion| motion.moving()),
        "release must schedule a return even without a reorder"
    );
    harness.run_steps(12);
    assert_eq!(harness.get_by_label("first.typ").rect(), before);
    assert!(harness.state().tabs.tab_drag.source().is_none());
    assert!(
        harness
            .state()
            .tabs
            .tab_motion
            .values()
            .all(|motion| !motion.moving())
    );
}

#[test]
fn tab_filetype_icon_precedes_the_filename_without_changing_its_accessible_name() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&context, root.path());
    app.document_mut().replace_loaded_unprojected(
        "sample".into(),
        root.path().join("paper.tex"),
        DocumentKind::Tex,
        None,
    );
    let mut ready = false;
    let mut harness = Harness::builder()
        .with_size(Vec2::new(600.0, 70.0))
        .build_ui_state(
            move |ui, app: &mut EditorApp| {
                if !ready {
                    theme::configure_editor_fonts(
                        ui.ctx(),
                        Default::default(),
                        Default::default(),
                        false,
                        400,
                        400,
                        None,
                    );
                    ready = true;
                    return;
                }
                let document = app.document();
                let tab = tab_widget(ui, document, true, true, 160.0);
                assert_eq!(
                    tab.visual.file_icon,
                    crate::file_icons::for_path(Some(Path::new("paper.tex")))
                );
                assert!(
                    tab.visual.title.rect.width() <= tab.title.rect.width() - TAB_FILE_ICON_WIDTH
                );
                tab.visual.paint(ui.painter());
            },
            app,
        );
    harness.run_steps(3);
    harness.get_by_label("paper.tex");
    harness.get_by_label("Preview paper.tex");
    harness.get_by_label("Close paper.tex");
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "fresh offscreen Glow viewport review; no desktop activation or input"]
fn file_icons_and_tab_drag_framebuffer_review() {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(".tiptoptyp/screenshots/agent-review/nerd-tabs");
    for (name, scale, dark) in [
        ("light", 1.0, false),
        ("light-2x", 2.0, false),
        ("dark", 1.0, true),
    ] {
        let context = egui::Context::default();
        let root = tempfile::tempdir().unwrap();
        let mut app = fixture(&context, root.path());
        app.append_tab(&context);
        app.document_mut().replace_loaded_unprojected(
            "second".into(),
            root.path().join("paper.tex"),
            DocumentKind::Tex,
            None,
        );
        app.append_tab(&context);
        app.document_mut().replace_loaded_unprojected(
            "".into(),
            root.path().join("paper.pdf"),
            DocumentKind::Pdf,
            None,
        );
        app.append_tab(&context);
        app.document_mut().replace_loaded_unprojected(
            "notes".into(),
            root.path().join("notes.md"),
            DocumentKind::Text,
            None,
        );
        let theme = crate::builtin_themes::find(if dark {
            "catppuccin-mocha"
        } else {
            "catppuccin-latte"
        })
        .unwrap();
        theme::set_imported_palette(&context, Some((dark, theme.palette)));
        theme::configure_styles(&context);
        context.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let mut renderer = crate::test_framebuffer::Framebuffer::new([
            (900.0 * scale) as u32,
            (320.0 * scale) as u32,
        ]);
        let mut drag_start = Pos2::ZERO;
        let mut drag_end = Pos2::ZERO;
        for step in 0..24 {
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 320.0))),
                time: Some(step as f64 / 60.0),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            if step == 8 {
                drag_start = app.tabs.tab_drag_rects[0].center();
                drag_end =
                    app.tabs.tab_drag_rects.last().unwrap().right_center() - Vec2::new(4.0, 0.0);
                input.events = vec![
                    egui::Event::PointerMoved(drag_start),
                    egui::Event::PointerButton {
                        pos: drag_start,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ];
            } else if step == 9 || step == 10 {
                input.events = vec![egui::Event::PointerMoved(
                    drag_start.lerp(drag_end, if step == 9 { 0.55 } else { 1.0 }),
                )];
            } else if step == 12 {
                input.events = vec![egui::Event::PointerButton {
                    pos: drag_end,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }];
            }
            let output = context.run_ui(input, |ui| {
                ui.painter()
                    .rect_filled(ui.max_rect(), 0.0, ui.visuals().panel_fill);
                app.show_tabs(ui, None);
                ui.separator();
                for path in [
                    "paper.typ",
                    "paper.tex",
                    "references.bib",
                    "paper.pdf",
                    "figure.png",
                    "notes.md",
                    "config.toml",
                    "data.json",
                    "source.rs",
                    "analysis.py",
                    "run.sh",
                    ".gitignore",
                ] {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                        assert!(crate::file_icons::paint(
                            ui.painter(),
                            rect.shrink(1.5),
                            crate::file_icons::for_path(Some(Path::new(path))),
                            ui.visuals().text_color()
                        ));
                        ui.label(path);
                    });
                }
            });
            let phase = match step {
                5 => Some("idle"),
                8 => Some("drag-start"),
                10 => Some("slide"),
                22 => Some("settled"),
                _ => None,
            };
            let path = phase.map(|phase| directory.join(format!("{name}-{phase}.png")));
            renderer.render(&context, output, path.as_deref());
        }
    }
}

#[test]
fn starting_another_drag_before_landing_does_not_drop_a_tab_from_the_paint_list() {
    let context = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let mut app = fixture(&context, root.path());
    app.append_tab(&context);
    app.document_mut().replace_loaded_unprojected(
        "second".into(),
        root.path().join("second.tex"),
        DocumentKind::Tex,
        None,
    );
    context
        .run_ui(
            egui::RawInput {
                time: Some(1.0),
                ..Default::default()
            },
            |ui| app.show_tabs(ui, None),
        )
        .drop_without_applying_deltas();
    for (index, id) in app.tabs.ids().collect::<Vec<_>>().into_iter().enumerate() {
        let x = app.tabs.tab_drag_rects[index].left();
        app.tabs
            .tab_motion
            .get_mut(&id)
            .unwrap()
            .update(x, Some(x + 10.0), 1.0);
    }
    let output = context.run_ui(
        egui::RawInput {
            time: Some(1.02),
            ..Default::default()
        },
        |ui| app.show_tabs(ui, None),
    );
    for title in ["first.typ", "second.tex"] {
        assert_eq!(output.shapes.iter().filter(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text == title)).count(), 1, "every tab must be painted exactly once, even with two landing animations: {title}");
    }
}
