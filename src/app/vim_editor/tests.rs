use super::*;

#[test]
fn vim_editor_applies_insert_escape_and_delete_in_input_order() {
    let directory = tempfile::tempdir().unwrap();
    let context = egui::Context::default();
    // Observe the real TextEdit result before the queued modal keys are routed.
    context.options_mut(|options| options.max_passes = 1.try_into().unwrap());
    let mut app = EditorApp::dormant_for_tests(&context, directory.path().to_owned());
    app.settings.vim_mode = true;
    app.document_mut().replace_unprojected_untitled("βeta");
    app.pending_editor_selection = Some(EditorSelection::Focus(0..0));

    let frame = |app: &mut EditorApp, events| {
        context
            .run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.handle_shortcuts(ui.ctx(), None);
                    app.show_editor(ui);
                },
            )
            .drop_without_applying_deltas();
    };
    frame(&mut app, Vec::new());
    frame(&mut app, Vec::new());
    assert!(context.memory(|memory| memory.has_focus(source_editor_id(&context))));

    let pressed = |key| egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    frame(
        &mut app,
        vec![
            pressed(egui::Key::I),
            egui::Event::Text("i".into()),
            egui::Event::Text("λ".into()),
            pressed(egui::Key::Escape),
            pressed(egui::Key::X),
            egui::Event::Text("x".into()),
        ],
    );
    assert_eq!(app.vim_source_mode(), Some(Mode::Insert));
    assert_eq!(app.document().source(), "λβeta");
    assert_eq!(app.vim_widget_cursor(&context).primary.index.0, 1);

    frame(&mut app, Vec::new());
    assert_eq!(app.vim_source_mode(), Some(Mode::Normal));
    assert_eq!(app.document().source(), "βeta");
    assert_eq!(app.vim_widget_cursor(&context).primary.index.0, 0);
    assert!(context.memory(|memory| memory.has_focus(source_editor_id(&context))));

    frame(&mut app, vec![egui::Event::Text("u".into())]);
    assert_eq!(app.document().source(), "λβeta");
    frame(&mut app, vec![egui::Event::Text("u".into())]);
    assert_eq!(app.document().source(), "βeta");
}

#[test]
fn vim_mode_badge_reserves_the_same_status_lane_for_every_mode() {
    let context = egui::Context::default();
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        let mut normal = None;
        for mode in Mode::ALL {
            context
                .run_ui(egui::RawInput::default(), |ui| {
                    ui.style_mut().override_font_id =
                        Some(egui::FontId::new(theme::TYPE.supporting, family.clone()));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let response = vim_mode_badge(ui, mode);
                        let width = response.rect.width();
                        let next = ui.cursor().min.x;
                        assert!(width > 10.0);
                        assert_eq!(
                            (width, next),
                            *normal.get_or_insert((width, next)),
                            "{mode:?}"
                        );
                    });
                })
                .drop_without_applying_deltas();
        }
    }
}
