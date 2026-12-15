//! Owned presentation state for an independently repainted Settings viewport.
//! The callback never borrows EditorApp or operates its workers/documents.
use super::{settings_panel::*, *};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ToolWindow {
    Typst,
    Tex,
}

impl ToolWindow {
    pub(super) const fn salt(self) -> &'static str {
        match self {
            Self::Typst => "tiptoptyp-typst-tools",
            Self::Tex => "tiptoptyp-tex-tools",
        }
    }
    pub(super) const fn section(self) -> SettingsSection {
        match self {
            Self::Typst => SettingsSection::TypstTools,
            Self::Tex => SettingsSection::TexTools,
        }
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct SettingsWindowInput {
    pub(super) visible: bool,
    pub(super) retain_when_closed: bool,
    pub(super) settings: Arc<AppSettings>,
    pub(super) theme_override: Option<CaptureThemeProfile>,
    pub(super) snapshot_scene: Option<UiSnapshotScene>,
    pub(super) font_catalog_revision: u64,
    pub(super) font_catalog_scanning: bool,
    pub(super) font_configuration: theme::FontConfiguration,
    pub(super) typst_tool: ToolResolution,
    pub(super) tinymist_tool: ToolResolution,
    pub(super) tex_tools: crate::tex::tools::TexTools,
    pub(super) project_root: PathBuf,
    pub(super) appearance: egui::Theme,
    pub(super) style: Arc<egui::Style>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{
        Harness,
        kittest::{Queryable as _, by},
    };

    #[test]
    fn separate_tool_windows_are_independent_and_search_only_their_own_controls() {
        assert_ne!(ToolWindow::Typst.salt(), ToolWindow::Tex.salt());
        for (tool, shared, other) in [
            (ToolWindow::Typst, "Shared with TeX tools", "tex-fmt"),
            (
                ToolWindow::Tex,
                "Shared with Typst tools",
                "formatterProseWrap",
            ),
        ] {
            let mut harness = settings_harness(SettingsWindow::tools(tool));
            harness.get_by_label(shared);
            assert!(harness.query_by_label("Open in separate window").is_none());
            harness.state_mut().ui.query = other.to_owned();
            harness.run();
            harness.get_by_label("No settings found");
            assert_eq!(harness.state().ui.category, tool.section());
            assert!(!harness.state().has_actions());
        }
    }

    #[test]
    fn dormant_settings_is_registered_hidden_and_close_retains_it_for_logic_reopen() {
        let context = egui::Context::default();
        context.set_embed_viewports(false);
        let shared = Arc::new(Mutex::new(SettingsWindow::default()));
        let captures = CaptureController::disabled_for_tests();
        let child = scoped_child_viewport_id(&context, "tiptoptyp-settings");
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            let mut snapshot = input(ui.ctx());
            snapshot.visible = false;
            snapshot.retain_when_closed = true;
            SettingsWindow::show(
                &shared,
                ui.ctx(),
                &captures,
                snapshot,
                status(),
                &FontCatalog::default(),
            );
        });
        assert_eq!(output.viewport_output[&child].builder.visible, Some(false));
        let callback = output.viewport_output[&child]
            .viewport_ui_cb
            .clone()
            .unwrap();
        output.textures_delta.clear();
        let mut raw = egui::RawInput {
            viewport_id: child,
            ..Default::default()
        };
        raw.viewports
            .entry(child)
            .or_default()
            .events
            .push(egui::ViewportEvent::Close);
        let mut output = context.run_ui(raw, |ui| callback(ui));
        let commands = &output.viewport_output[&child].commands;
        assert!(
            commands
                .iter()
                .any(|command| matches!(command, egui::ViewportCommand::CancelClose))
        );
        assert!(
            commands
                .iter()
                .any(|command| matches!(command, egui::ViewportCommand::Visible(false)))
        );
        output.textures_delta.clear();
        assert!(shared.lock().unwrap().has_actions());
    }

    #[test]
    fn settings_search_native_edit_commands_and_preference_clicks_survive_deferred_delivery() {
        let mut window = SettingsWindow::default();
        window.ui.query = "theme".into();
        let mut harness = settings_harness(window);
        harness.run();
        harness
            .get(by().role(egui::accesskit::Role::TextInput).value("theme"))
            .focus();
        harness.run();
        assert!(
            harness
                .state_mut()
                .queue_edit_command(AppCommand::SelectAll)
        );
        harness.run();
        harness
            .get(by().role(egui::accesskit::Role::TextInput).value("theme"))
            .type_text("fonts");
        harness.run();
        assert_eq!(harness.state().ui.query, "fonts");
        assert!(
            harness
                .query(
                    by().label("Invert colors")
                        .role(egui::accesskit::Role::CheckBox)
                )
                .is_none()
        );
        harness.get_by_label("Color adjustments").click();
        harness.run();
        harness
            .get(
                by().label("Invert colors")
                    .predicate(|node| node.role() == egui::accesskit::Role::CheckBox),
            )
            .click();
        harness.run();
        assert!(
            harness
                .state()
                .input
                .as_ref()
                .unwrap()
                .settings
                .theme_invert
        );
        assert!(harness.state().edit.is_some());
        let mut live = AppSettings::default();
        harness.state_mut().take_actions(&mut live);
        assert!(live.theme_invert);
        harness.run();
        assert!(
            !harness.state().has_actions(),
            "idle frames must not duplicate edits"
        );
    }

    #[test]
    fn inactive_window_timeout_is_editable_and_retained_while_opted_out() {
        use egui::accesskit::{Action, ActionData, ActionRequest, Role};
        use egui_kittest::kittest::NodeT as _;

        let mut window = SettingsWindow::default();
        window.ui.category = SettingsSection::Editor;
        let mut harness = settings_harness(window);
        let enabled = by()
            .label("Reduce memory in inactive windows")
            .role(Role::CheckBox);
        let timeout = by().label("Reduce memory after").role(Role::SpinButton);
        let mut live = AppSettings::default();

        let (target_node, target_tree) = harness.get(timeout.clone()).accesskit_node().locate();
        harness.event(egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::SetValue,
            target_node,
            target_tree,
            data: Some(ActionData::NumericValue(0.5)),
        }));
        harness.run();
        harness.state_mut().take_actions(&mut live);
        assert_eq!(live.park_inactive_after_ms, 500);

        harness.get(enabled.clone()).click();
        harness.run();
        harness.state_mut().take_actions(&mut live);
        assert!(harness.get(timeout.clone()).accesskit_node().is_disabled());
        assert_eq!(live.background_parking_timeout(), None);
        assert_eq!(live.park_inactive_after_ms, 500);

        harness.get(enabled).click();
        harness.run();
        harness.state_mut().take_actions(&mut live);
        assert!(!harness.get(timeout).accesskit_node().is_disabled());
        assert_eq!(
            live.background_parking_timeout(),
            Some(Duration::from_millis(500))
        );
    }

    #[test]
    fn settings_local_select_all_keeps_its_position_between_native_text_events() {
        for key in [egui::Key::A, egui::Key::K] {
            let context = egui::Context::default();
            let mut snapshot = input(&context);
            Arc::make_mut(&mut snapshot.settings)
                .shortcut_overrides
                .set(
                    ShortcutAction::SelectAll,
                    Some(crate::shortcuts::ShortcutChord::primary(key)),
                );
            let mut window = SettingsWindow::default();
            window.synchronize(snapshot, &FontCatalog::default());
            window.ui.query = "old query".into();
            let mut harness = settings_harness(window);
            harness
                .get(
                    by().role(egui::accesskit::Role::TextInput)
                        .value("old query"),
                )
                .focus();
            harness.run();
            assert!(harness.state().text_input_focused);
            let shortcut = harness
                .state()
                .input
                .as_ref()
                .unwrap()
                .settings
                .effective_shortcuts()
                .egui(ShortcutAction::SelectAll)
                .unwrap();
            harness.input_mut().events.extend([
                egui::Event::Text("x".into()),
                egui::Event::Key {
                    key: shortcut.logical_key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: shortcut.modifiers,
                },
                egui::Event::Text("y".into()),
            ]);
            harness.run_steps(2);
            assert_eq!(harness.state().ui.query, "y", "{key:?}");
            assert!(harness.state().menu_commands.is_empty());
            harness.run_steps(2);
            assert_eq!(harness.state().ui.query, "y", "idle replay: {key:?}");
        }
    }

    #[test]
    fn settings_older_native_edit_commands_precede_text_in_fifo_order() {
        let mut window = SettingsWindow::default();
        window.ui.query = "old query".into();
        let mut harness = settings_harness(window);
        harness
            .get(
                by().role(egui::accesskit::Role::TextInput)
                    .value("old query"),
            )
            .focus();
        harness.run();
        for command in [AppCommand::SelectAll, AppCommand::Cut] {
            assert!(harness.state_mut().queue_edit_command(command));
        }
        harness
            .input_mut()
            .events
            .push(egui::Event::Text("replacement".into()));
        harness.run_steps(2);
        assert_eq!(harness.state().ui.query, "replacement");
        assert!(harness.state().menu_commands.is_empty());
        harness.run_steps(2);
        assert_eq!(harness.state().ui.query, "replacement");
    }

    #[test]
    fn settings_search_focus_request_targets_the_search_field() {
        let mut window = SettingsWindow::default();
        window.ui.query = "theme".into();
        let mut harness = settings_harness(window);
        harness.run();
        let shortcut = harness
            .state()
            .input
            .as_ref()
            .unwrap()
            .settings
            .effective_shortcuts()
            .egui(ShortcutAction::Find)
            .unwrap();
        harness.key_press_modifiers(shortcut.modifiers, shortcut.logical_key);
        harness.run();
        assert!(
            harness
                .get(by().role(egui::accesskit::Role::TextInput).value("theme"))
                .is_focused(),
            "Cmd+F in Settings should focus the settings search field"
        );
        harness.key_press_modifiers(shortcut.modifiers, shortcut.logical_key);
        harness.run();
        assert_eq!(harness.state().ui.query, "theme");
        assert!(
            harness
                .get(by().role(egui::accesskit::Role::TextInput).value("theme"))
                .is_focused(),
            "repeated Cmd+F should reuse the same focused search field"
        );
    }

    #[test]
    fn settings_close_shortcut_is_consumed_by_the_settings_owner() {
        let window = SettingsWindow::default();
        let mut harness = settings_harness(window);
        harness.run();
        let shortcut = harness
            .state()
            .input
            .as_ref()
            .unwrap()
            .settings
            .effective_shortcuts()
            .egui(ShortcutAction::CloseTab)
            .unwrap();
        harness.key_press_modifiers(shortcut.modifiers, shortcut.logical_key);
        harness.run();
        let mut settings = AppSettings::default();
        let (_, close) = harness.state_mut().take_actions(&mut settings);
        assert!(close, "Cmd+W should close the Settings panel");
    }

    fn open_reference(harness: &mut Harness<'_, SettingsWindow>) {
        harness.state_mut().ui.category = SettingsSection::Grammar;
        harness.run();
        harness.get_by_label("Harper offline reference").click();
        harness.run();
        assert!(super::super::tool_reference::is_open(&harness.ctx));
    }

    #[test]
    fn autofixing_settings_toggle_each_rule_and_keep_model_downloads_separate() {
        let mut window = SettingsWindow::default();
        window.ui.category = SettingsSection::Grammar;
        let mut harness = settings_harness(window);
        harness.get_by_label("Download Liquid");
        assert!(harness.query_by_label("Download fix model").is_none());
        assert!(!harness.state().has_actions());

        harness.state_mut().ui.category = SettingsSection::Autofixing;
        harness.run_steps(2);
        harness.get_by_label("Download fix model");
        assert!(harness.query_by_label("Download Liquid").is_none());
        assert!(
            !harness.state().has_actions(),
            "opening the category must not prepare a model or change settings"
        );
        for &rule in crate::tex::autofix::Rule::ALL {
            let mut expected = harness
                .state()
                .input
                .as_ref()
                .unwrap()
                .settings
                .autofix
                .clone();
            let was_enabled = rule.enabled(&expected);
            rule.set_enabled(&mut expected, !was_enabled);
            harness.get_by_label(rule.label()).click();
            harness.run_steps(2);
            assert_eq!(
                harness.state().input.as_ref().unwrap().settings.autofix,
                expected,
                "only {} may change",
                rule.id()
            );
        }
        let mut active = AppSettings::default();
        let (actions, close) = harness.state_mut().take_actions(&mut active);
        assert!(actions.is_empty() && !close);
        assert_eq!(
            active.autofix,
            harness.state().input.as_ref().unwrap().settings.autofix
        );

        harness.get_by_label("Download fix model").click();
        harness.run_steps(2);
        let (actions, close) = harness.state_mut().take_actions(&mut active);
        assert!(!close);
        assert!(matches!(
            actions.as_slice(),
            [SettingsAction::DownloadDiagnosticFix]
        ));
        harness.run_steps(2);
        assert!(
            !harness.state().has_actions(),
            "idle frames must not duplicate settings or download actions"
        );
    }

    #[test]
    fn autofix_save_checkboxes_default_off_and_publish_independent_choices() {
        let mut window = SettingsWindow::default();
        window.ui.category = SettingsSection::Autofixing;
        let mut harness = settings_harness(window);
        let settings = &harness.state().input.as_ref().unwrap().settings;
        assert!(!settings.autofix_on_manual_save);
        assert!(!settings.autofix_on_autosave);
        let rules = settings.autofix.clone();
        assert!(!harness.state().has_actions());
        let mut live = AppSettings::default();
        live.line_wrap = !live.line_wrap;
        for (label, manual, automatic) in [
            ("Autofix on manual save", true, false),
            ("Autofix on autosave", true, true),
            ("Autofix on manual save", false, true),
            ("Autofix on autosave", false, false),
        ] {
            harness.get_by_label(label).click();
            harness.run_steps(2);
            let settings = &harness.state().input.as_ref().unwrap().settings;
            assert_eq!(settings.autofix_on_manual_save, manual);
            assert_eq!(settings.autofix_on_autosave, automatic);
            let (actions, close) = harness.state_mut().take_actions(&mut live);
            assert!(actions.is_empty() && !close);
            assert_eq!(live.autofix_on_manual_save, manual);
            assert_eq!(live.autofix_on_autosave, automatic);
            assert!(!live.line_wrap);
            assert_eq!(live.autofix, rules);
            let saved =
                crate::settings_json::parse(&serde_json::to_string(&live).unwrap()).unwrap();
            assert_eq!(saved, live);
            harness.run_steps(2);
            assert!(!harness.state().has_actions());
        }
    }

    #[test]
    fn settings_native_menu_close_dismisses_reference_before_the_settings_window() {
        let mut harness = settings_harness(SettingsWindow::default());
        open_reference(&mut harness);
        harness.state_mut().request_close();
        assert!(!harness.state().close_requested);
        harness.run();
        assert!(!super::super::tool_reference::is_open(&harness.ctx));
        assert!(!harness.state().close_requested);
        let (_, close) = harness
            .state_mut()
            .take_actions(&mut AppSettings::default());
        assert!(
            !close,
            "closing the reference must retain its Settings window"
        );
        harness.state_mut().request_close();
        harness.run();
        let (_, close) = harness
            .state_mut()
            .take_actions(&mut AppSettings::default());
        assert!(close, "the next native Close targets Settings itself");
    }

    #[test]
    fn settings_native_menu_find_cannot_focus_the_form_behind_a_reference() {
        let mut harness = settings_harness(SettingsWindow::default());
        open_reference(&mut harness);
        assert!(!harness.state().ui.focus_search);
        harness.state_mut().request_search_focus();
        assert!(!harness.state().ui.focus_search);
        harness.run();
        assert!(super::super::tool_reference::is_open(&harness.ctx));
        assert!(!harness.state().ui.focus_search);
        assert!(!harness.get_by_label("Search settings").is_focused());
        assert!(!harness.state().close_requested);
        harness.get_by_label("Close reference").click();
        harness.run();
        harness.state_mut().request_search_focus();
        harness.run();
        assert!(harness.get_by_label("Search settings").is_focused());
    }

    #[test]
    fn reference_keeps_minimize_and_fullscreen_shortcuts_with_its_settings_window() {
        for action in [ShortcutAction::Minimize, ShortcutAction::ToggleFullscreen] {
            let mut harness = settings_harness(SettingsWindow::default());
            open_reference(&mut harness);
            let shortcut = harness
                .state()
                .input
                .as_ref()
                .unwrap()
                .settings
                .effective_shortcuts()
                .egui(action)
                .unwrap();
            harness.input_mut().events.push(egui::Event::Key {
                key: shortcut.logical_key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: shortcut.modifiers,
            });
            harness.step();
            assert!(super::super::tool_reference::is_open(&harness.ctx));
            assert!(!harness.state().close_requested);
            assert!(
                harness.output().viewport_output[&harness.ctx.viewport_id()]
                    .commands
                    .iter()
                    .any(|command| match action {
                        ShortcutAction::Minimize =>
                            matches!(command, egui::ViewportCommand::Minimized(true)),
                        ShortcutAction::ToggleFullscreen =>
                            matches!(command, egui::ViewportCommand::Fullscreen(true)),
                        _ => unreachable!(),
                    })
            );
        }
    }

    #[test]
    fn settings_uses_the_binding_that_captured_a_child_shortcut() {
        let context = egui::Context::default();
        let mut snapshot = input(&context);
        Arc::make_mut(&mut snapshot.settings)
            .shortcut_overrides
            .set(
                ShortcutAction::CloseTab,
                Some(crate::shortcuts::ShortcutChord::primary(egui::Key::K)),
            );
        let mut window = SettingsWindow::default();
        window.synchronize(snapshot, &FontCatalog::default());
        let mut harness = settings_harness(window);
        harness.run();
        let shortcut = harness
            .state()
            .input
            .as_ref()
            .unwrap()
            .settings
            .effective_shortcuts()
            .egui(ShortcutAction::CloseTab)
            .unwrap();
        harness.key_press_modifiers(shortcut.modifiers, shortcut.logical_key);
        harness.run();
        let mut settings = AppSettings::default();
        let (_, close) = harness.state_mut().take_actions(&mut settings);
        assert!(
            close,
            "Settings should close on its effective custom binding"
        );
    }

    #[test]
    fn document_shortcuts_do_not_interrupt_settings_search_typing() {
        let mut window = SettingsWindow::default();
        window.ui.query = "back".into();
        let mut harness = settings_harness(window);
        harness.run();
        harness
            .get(by().role(egui::accesskit::Role::TextInput).value("back"))
            .focus();
        harness.run();
        for action in [
            ShortcutAction::New,
            ShortcutAction::Save,
            ShortcutAction::Panel,
            ShortcutAction::Compile,
            ShortcutAction::ToggleLineWrap,
        ] {
            let shortcut = harness
                .state()
                .input
                .as_ref()
                .unwrap()
                .settings
                .effective_shortcuts()
                .egui(action)
                .unwrap();
            harness.key_press_modifiers(shortcut.modifiers, shortcut.logical_key);
            harness.run();
            assert_eq!(harness.state().ui.query, "back", "{action:?}");
            assert!(!harness.state().close_requested, "{action:?}");
        }
        harness
            .get(by().role(egui::accesskit::Role::TextInput).value("back"))
            .type_text("end");
        harness.run();
        assert_eq!(harness.state().ui.query, "backend");
    }

    #[test]
    fn minimize_shortcut_targets_the_settings_viewport() {
        let mut harness = settings_harness(SettingsWindow::default());
        let shortcut = harness
            .state()
            .input
            .as_ref()
            .unwrap()
            .settings
            .effective_shortcuts()
            .egui(ShortcutAction::Minimize)
            .unwrap();
        harness.input_mut().events.push(egui::Event::Key {
            key: shortcut.logical_key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: shortcut.modifiers,
        });
        harness.step();
        assert!(
            harness.output().viewport_output[&harness.ctx.viewport_id()]
                .commands
                .iter()
                .any(|command| matches!(command, egui::ViewportCommand::Minimized(true)))
        );
    }

    #[test]
    fn json_find_stays_in_json_and_keeps_typed_query_focused() {
        let mut harness = settings_harness(SettingsWindow::default());
        harness.run();
        harness.get_by_label("Edit settings as JSON").click();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
        harness.run();
        assert!(harness.state().ui.shows_json());
        assert!(harness.state().ui.json_search);
        let input = harness.get(by().role(egui::accesskit::Role::TextInput));
        input.type_text("writing");
        harness.run();
        harness
            .get(by().role(egui::accesskit::Role::TextInput))
            .type_text("_language");
        harness.run();
        assert_eq!(harness.state().ui.json_query, "writing_language");
        assert!(harness.state().ui.shows_json());
        assert!(harness.state().ui.json_match.is_some());
        harness.key_press(egui::Key::Enter);
        harness.run();
        let editor = harness.get(by().role(egui::accesskit::Role::MultilineTextInput));
        editor.type_text("replacement_key");
        harness.run();
        let draft = harness.state().ui.json_draft.as_ref().unwrap();
        assert!(draft.text.contains("replacement_key"));
        assert!(!draft.text.contains("writing_language"));
        assert_eq!(harness.state().ui.json_query, "writing_language");
    }
    #[test]
    fn settings_json_rejects_invalid_text_then_saves_valid_edits() {
        let mut harness = settings_harness(SettingsWindow::default());
        harness.run();
        harness.get_by_label("Edit settings as JSON").click();
        harness.run();
        harness
            .get(by().role(egui::accesskit::Role::MultilineTextInput))
            .focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.run();
        harness
            .get(by().role(egui::accesskit::Role::MultilineTextInput))
            .type_text("{broken");
        harness.run();
        assert!(
            harness
                .state()
                .ui
                .json_draft
                .as_ref()
                .unwrap()
                .validation
                .is_err()
        );
        assert!(!harness.state().has_actions());
        harness.get_by_label("Reload current settings").click();
        harness.run();
        let mut edited = (*harness.state().input.as_ref().unwrap().settings).clone();
        edited.writing_language = crate::settings::WritingLanguage::American;
        let text = serde_json::to_string_pretty(&edited).unwrap();
        harness
            .get(by().role(egui::accesskit::Role::MultilineTextInput))
            .focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.run();
        harness
            .get(by().role(egui::accesskit::Role::MultilineTextInput))
            .type_text(&text);
        harness.run();
        assert!(
            harness
                .state()
                .ui
                .json_draft
                .as_ref()
                .unwrap()
                .validation
                .is_ok()
        );
        harness.get_by_label("Save JSON settings").click();
        harness.run();
        let mut saved = AppSettings::default();
        harness.state_mut().take_actions(&mut saved);
        assert_eq!(
            saved.writing_language,
            crate::settings::WritingLanguage::American
        );
        let input = harness.state_mut().input.as_mut().unwrap();
        Arc::make_mut(&mut input.settings).ui_scale_percent = 125;
        harness.run();
        assert_eq!(
            harness
                .state()
                .ui
                .json_draft
                .as_ref()
                .unwrap()
                .validation
                .as_ref()
                .unwrap()
                .ui_scale_percent,
            125,
            "an unmodified JSON draft follows form changes"
        );
    }

    #[test]
    fn compact_json_toolbar_and_find_keep_controls_inside_the_window_and_leave_editor_space() {
        for width in [360.0, 730.0] {
            let mut harness = settings_harness(SettingsWindow::default());
            harness.state_mut().ui.mode = super::settings_panel::SettingsMode::Json;
            harness.set_size(Vec2::new(width, 420.0));
            harness.run();
            let mut toolbar_bottom = 0.0_f32;
            for label in [
                "Save JSON settings",
                "Reload current settings",
                "Valid settings",
            ] {
                let bounds = harness.get_by_label(label).rect();
                assert!(
                    bounds.left() >= 0.0 && bounds.right() <= width,
                    "{label}: {bounds:?}"
                );
                toolbar_bottom = toolbar_bottom.max(bounds.bottom());
            }
            let editor = harness
                .get(by().role(egui::accesskit::Role::MultilineTextInput))
                .rect();
            assert!(
                editor.top() <= toolbar_bottom + 16.0,
                "toolbar wastes editor space: {editor:?}"
            );
            assert!(editor.top() < 115.0, "{width}px: {editor:?}");
            if width > 600.0 {
                let save = harness.get_by_label("Save JSON settings").rect();
                let status = harness.get_by_label("Valid settings").rect();
                assert!((save.center().y - status.center().y).abs() < 1.0);
            }
            harness.state_mut().ui.json_search = true;
            harness.state_mut().ui.focus_search = true;
            harness.run();
            for label in ["Find in JSON", "Next match", "Close search"] {
                let bounds = harness.get_by_label(label).rect();
                assert!(
                    bounds.left() >= 0.0 && bounds.right() <= width,
                    "{label}: {bounds:?}"
                );
            }
            let query = harness.get_by_label("Find in JSON");
            assert!(query.is_focused());
            assert!(query.rect().width() >= 80.0, "query squeezed at {width}px");
            assert!(
                query.rect().top() < 125.0,
                "find row uses remaining window height: {:?}",
                query.rect()
            );
            let editor = harness
                .get(by().role(egui::accesskit::Role::MultilineTextInput))
                .rect();
            assert!(
                editor.top() <= query.rect().bottom() + 16.0 && editor.top() < 160.0,
                "find hides JSON editor: {editor:?}"
            );
            assert!(harness.state().ui.shows_json());
        }
    }

    #[test]
    fn settings_keyboard_shortcuts_command_opens_its_local_editor() {
        let mut harness = settings_harness(SettingsWindow::default());
        let shortcut = harness
            .state()
            .input
            .as_ref()
            .unwrap()
            .settings
            .effective_shortcuts()
            .egui(ShortcutAction::KeyboardShortcuts)
            .unwrap();
        harness.key_press_modifiers(shortcut.modifiers, shortcut.logical_key);
        harness.run();
        let mut settings = AppSettings::default();
        let (actions, close) = harness.state_mut().take_actions(&mut settings);
        assert!(!close);
        assert!(matches!(
            actions.as_slice(),
            [SettingsAction::ShowShortcuts]
        ));
    }

    #[test]
    fn help_and_editor_preferences_use_the_settings_owner_and_persist() {
        let mut harness = settings_harness(SettingsWindow::default());
        harness.run();
        harness
            .get(
                by().label("Help & tips")
                    .predicate(|n| n.role() == egui::accesskit::Role::Button),
            )
            .click();
        harness.run();
        assert!(harness.state().ui.shows_help());
        harness.get_by_label("Editor shortcuts");
        harness.get_by_label("Leave part of your code untouched");
        harness.get_by_label("Preview shortcuts").click();
        harness.run();
        harness.get_by_label_contains(
            "Typst with Tinymist: the engine gear refreshes the live preview.",
        );
        harness.get_by_label_contains(
            "In PDFium, the compiler button saves the PDF beside the source.",
        );
        harness.get_by_label_contains("choose each direction’s gesture for both Typst and TeX");
        harness
            .get(
                by().label("Help & tips")
                    .predicate(|n| n.role() == egui::accesskit::Role::Button),
            )
            .click();
        harness.run();
        harness.state_mut().ui.category = SettingsSection::Editor;
        harness.run();
        for label in [
            "Indentation guides",
            "Highlight uses of local definitions",
            "Wrap lines",
        ] {
            harness
                .get(
                    by().label(label)
                        .predicate(|n| n.role() == egui::accesskit::Role::CheckBox),
                )
                .click();
            harness.run();
        }
        let mut live = AppSettings::default();
        harness.state_mut().take_actions(&mut live);
        assert!(!live.indentation_guides);
        assert!(live.highlight_local_uses);
        assert!(!live.line_wrap);
        harness.get(
            by().label("Sticky context rows")
                .role(egui::accesskit::Role::CheckBox),
        );
        assert!(
            harness
                .query_by_label("Typst sticky context rows")
                .is_none()
        );
        assert!(harness.query_by_label("Text to match").is_none());
        let context = harness.ctx.clone();
        harness.state_mut().ui.reveal_target(
            SettingsTarget::TextHighlights,
            &context,
            context.viewport_id(),
        );
        harness.run_steps(6);
        let first = harness
            .get(by().role(egui::accesskit::Role::TextInput).value("TODO:"))
            .rect();
        let second = harness
            .get(by().role(egui::accesskit::Role::TextInput).value("FIXME:"))
            .rect();
        assert_eq!(first.left(), second.left());
        assert!(second.top() >= first.bottom());
        let header = harness.get(by().label("Text to match")).rect();
        assert!(header.left() >= first.left() && header.right() <= first.right());
        harness.get(by().label("Add highlight")).click();
        harness.run();
        harness.state_mut().take_actions(&mut live);
        assert_eq!(live.highlight_rules.len(), 3);
        assert_eq!(live.highlight_rules[2].text, "#mycomment");
        let draft = crate::settings_json::Draft::new(&live);
        assert_eq!(draft.validation.unwrap(), live);
    }

    #[test]
    fn settings_search_crosses_categories_and_retains_query_and_form_edits() {
        let mut window = SettingsWindow::default();
        window.ui.query = "Wrap lines".into();
        let mut harness = settings_harness(window);
        harness.state_mut().ui.category = SettingsSection::Templates;
        harness.run();
        harness
            .get(by().label("Wrap lines").role(egui::accesskit::Role::Button))
            .click();
        harness.run();
        assert_eq!(harness.state().ui.category, SettingsSection::Editor);
        assert!(harness.state().ui.scroll_target.is_none());
        harness
            .get(
                by().label("Wrap lines")
                    .role(egui::accesskit::Role::CheckBox),
            )
            .click();
        harness.run();
        assert!(!harness.state().input.as_ref().unwrap().settings.line_wrap);
        harness.state_mut().ui.query = "Hue shift".into();
        harness.run();
        harness
            .get(by().label("Hue shift").role(egui::accesskit::Role::Button))
            .click();
        harness.run();
        assert_eq!(harness.state().ui.category, SettingsSection::Appearance);
        assert_eq!(harness.state().ui.query, "Hue shift");
        harness.get(
            by().label("Invert colors")
                .role(egui::accesskit::Role::CheckBox),
        );
        assert!(harness.state().ui.scroll_target.is_none());
        harness.state_mut().ui.category = SettingsSection::TypstTools;
        harness.run();
        assert_eq!(
            harness.state().ui.category,
            SettingsSection::TypstTools,
            "the consumed search jump must not force users back on later frames"
        );
        assert_eq!(harness.state().ui.query, "Hue shift");
        let mut settings = AppSettings::default();
        harness.state_mut().take_actions(&mut settings);
        assert!(!settings.line_wrap);
    }

    #[test]
    fn settings_search_arrows_open_the_ranked_result_and_focus_the_form() {
        let mut window = SettingsWindow::default();
        window.ui.query = "line".into();
        window.ui.focus_search = true;
        let mut harness = settings_harness(window);

        harness.key_press(egui::Key::ArrowDown);
        harness.run();
        harness.key_press(egui::Key::ArrowDown);
        harness.run();
        harness.key_press(egui::Key::ArrowUp);
        harness.run();
        harness.key_press_modifiers(Modifiers::SHIFT, egui::Key::ArrowUp);
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(
            settings_highlight(&harness.ctx, egui::ViewportId::ROOT),
            Some(SettingsTarget::WrapLines),
        );

        assert_eq!(harness.state().ui.category, SettingsSection::Editor);
        assert!(
            harness
                .get(
                    by().label("Wrap lines")
                        .role(egui::accesskit::Role::CheckBox)
                )
                .is_focused()
        );
        assert!(harness.state().input.as_ref().unwrap().settings.line_wrap);
        harness.key_press(egui::Key::Space);
        harness.run();
        assert!(!harness.state().input.as_ref().unwrap().settings.line_wrap);

        let mut window = SettingsWindow::default();
        window.ui.query = "Line numbers".into();
        window.ui.focus_search = true;
        let mut harness = settings_harness(window);
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert!(
            harness
                .get(
                    by().label("Line numbers")
                        .role(egui::accesskit::Role::CheckBox)
                )
                .is_focused()
        );
    }

    #[test]
    fn settings_navigation_and_page_sample_fit_narrow_and_wide_windows() {
        let mut harness = settings_harness(SettingsWindow::default());
        for width in [360.0, 500.0, 730.0] {
            harness.set_size(Vec2::new(width, 1800.0));
            harness.run();
            for label in [
                "Search settings",
                "Page appearance sample",
                "Comfy background",
                "Comfy text",
                "Fixed tab width",
            ] {
                let rect = harness.get_by_label(label).rect();
                assert!(
                    rect.left() >= 0.0 && rect.right() <= width,
                    "{label} escaped {width}px window: {rect:?}"
                );
            }
        }
    }

    #[test]
    fn short_wide_settings_keeps_every_category_reachable_without_widening_the_sidebar() {
        let mut harness = settings_harness(SettingsWindow::default());
        harness.set_size(Vec2::new(730.0, 260.0));
        harness.ctx.style_mut_of(harness.ctx.theme(), |style| {
            for kind in [egui::TextStyle::Body, egui::TextStyle::Button] {
                style.text_styles.get_mut(&kind).unwrap().size = 22.0;
            }
        });
        // Search results and an accessible larger font reduce the rail's
        // available height, so the final categories must remain reachable.
        harness.state_mut().ui.query = "font".into();
        harness.run();
        let query = by().role(egui::accesskit::Role::Button).label("Templates");
        let last_before = harness.get(query.clone()).rect();
        assert!(
            last_before.bottom() > 260.0,
            "the search-results fixture must genuinely overflow: {last_before:?}"
        );
        let appearance = harness
            .get(by().role(egui::accesskit::Role::Button).label("Appearance"))
            .rect();
        harness.input_mut().events.extend([
            egui::Event::PointerMoved(appearance.center()),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                phase: egui::TouchPhase::Move,
                delta: Vec2::new(0.0, -1000.0),
                modifiers: Modifiers::NONE,
            },
        ]);
        harness.run_steps(16);
        harness.run();
        let last_after = harness.get(query.clone()).rect();
        assert!(
            last_after.bottom() <= 260.0,
            "last category must scroll inside the window: {last_after:?}"
        );
        assert!(
            last_after.top() < last_before.top(),
            "the category list must actually scroll"
        );
        assert!(
            (last_after.width() - last_before.width()).abs() < 0.01,
            "scrollbars must not change category width"
        );
        harness.get(query).click();
        harness.run();
        assert_eq!(harness.state().ui.category, SettingsSection::Templates);
        assert!(harness.get_by_label("Search settings").rect().top() >= 0.0);
    }

    #[test]
    fn settings_search_has_a_full_width_horizontal_separator_at_both_window_sizes() {
        let mut harness = settings_harness(SettingsWindow::default());
        for width in [360.0, 730.0] {
            harness.set_size(Vec2::new(width, 1800.0));
            harness.run();
            let search = harness.get_by_label("Search settings").rect();
            assert!(
                harness.output().shapes.iter().any(|shape| {
                    if let egui::Shape::LineSegment { points, .. } = &shape.shape {
                        let [left, right] = *points;
                        (left.y - right.y).abs() < 0.01
                            && left.y > search.bottom()
                            && left.y < search.bottom() + 20.0
                            && left.x <= search.left()
                            && right.x >= search.right()
                    } else {
                        false
                    }
                }),
                "missing full-width search separator at {width}px"
            );
        }
    }

    #[test]
    fn settings_invalid_tool_drafts_survive_wide_narrow_wide_navigation() {
        let mut harness = settings_harness(SettingsWindow::default());
        harness.set_size(Vec2::new(900.0, 4000.0));
        harness.state_mut().ui.category = SettingsSection::TypstTools;
        harness.run();
        let saved = harness.state().input.as_ref().unwrap().settings.clone();
        harness
            .get_by_label("Tinymist configuration (JSON)")
            .click();
        harness.run();
        harness
            .get(by().role(egui::accesskit::Role::MultilineTextInput))
            .focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness
            .get(by().role(egui::accesskit::Role::MultilineTextInput))
            .type_text("{ unfinished");
        harness.run();
        harness
            .query_all(by().label("Command customization"))
            .next()
            .unwrap()
            .click();
        harness.run();
        let arguments = saved.typst.command.arguments.as_str();
        harness
            .get(
                by().role(egui::accesskit::Role::MultilineTextInput)
                    .value(arguments),
            )
            .focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness
            .get(
                by().role(egui::accesskit::Role::MultilineTextInput)
                    .value(arguments),
            )
            .type_text("\"unfinished");
        harness.run();
        for width in [500.0, 900.0] {
            harness.set_size(Vec2::new(width, 4000.0));
            harness.run();
            harness.get(
                by().role(egui::accesskit::Role::MultilineTextInput)
                    .value("{ unfinished"),
            );
            harness.get(
                by().role(egui::accesskit::Role::MultilineTextInput)
                    .value("\"unfinished"),
            );
            assert_eq!(
                harness.state().input.as_ref().unwrap().settings,
                saved,
                "invalid unsaved drafts must never alter live preferences"
            );
        }
    }

    #[test]
    fn incomplete_form_values_stay_local_until_the_user_completes_them() {
        use crate::settings::ToolMode;
        let mut window = SettingsWindow::default();
        window.ui.category = SettingsSection::TypstTools;
        let mut harness = settings_harness(window);
        let mut active = (*harness.state().input.as_ref().unwrap().settings).clone();
        harness
            .query_all(by().label("Custom path"))
            .next()
            .unwrap()
            .click();
        harness.run_steps(2);
        assert_eq!(*harness.state().input.as_ref().unwrap().settings, active);
        assert!(!harness.state().has_actions());
        assert_eq!(
            harness
                .state()
                .ui
                .form_draft
                .as_ref()
                .unwrap()
                .edited
                .typst
                .mode,
            ToolMode::Custom
        );
        harness.get_by_label("typst: custom path cannot be empty");
        let custom_path = by()
            .role(egui::accesskit::Role::TextInput)
            .predicate(|node| node.placeholder() == Some("/absolute/path/to/executable"));
        // This exercises settings publication, independently of the hovered
        // button's tooltip timer and its requests for subsequent frames.
        harness.input_mut().events.push(egui::Event::PointerGone);
        harness.get(custom_path.clone()).focus();
        harness.run_steps(2);
        assert!(harness.get(custom_path.clone()).is_focused());
        harness.get(custom_path).type_text("/test/typst");
        harness.run_steps(2);
        assert!(harness.state().ui.form_draft.is_none());
        harness.state_mut().take_actions(&mut active);
        assert_eq!(active.typst.mode, ToolMode::Custom);
        assert_eq!(active.typst.custom_path, "/test/typst");
        harness.run_steps(2);
        assert!(
            !harness.state().has_actions(),
            "idle frames must not republish the edit"
        );

        harness.state_mut().ui.category = SettingsSection::Grammar;
        harness.run_steps(2);
        let folder = by()
            .role(egui::accesskit::Role::TextInput)
            .predicate(|node| node.placeholder() == Some("Default app data folder"));
        harness.get(folder.clone()).focus();
        harness.run_steps(2);
        assert!(harness.get(folder.clone()).is_focused());
        harness.get(folder.clone()).type_text("unfinished");
        harness.run_steps(2);
        let saved = active.clone();
        harness.state_mut().take_actions(&mut active);
        assert_eq!(
            active, saved,
            "a relative folder must not reach active settings"
        );
        assert_eq!(
            harness
                .state()
                .ui
                .form_draft
                .as_ref()
                .unwrap()
                .edited
                .liquid_cache_directory,
            "unfinished"
        );
        harness.state_mut().ui.category = SettingsSection::Editor;
        harness.run_steps(2);
        harness.state_mut().ui.category = SettingsSection::Grammar;
        harness.run_steps(2);
        // egui omits the placeholder once the field contains text.
        let unfinished_folder = by()
            .role(egui::accesskit::Role::TextInput)
            .value("unfinished");
        harness.get(unfinished_folder.clone()).focus();
        harness.run_steps(2);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.get(unfinished_folder).type_text("/test/models");
        harness.run_steps(2);
        assert!(harness.state().ui.form_draft.is_none());
        harness.state_mut().take_actions(&mut active);
        assert_eq!(active.liquid_cache_directory, "/test/models");
        assert_eq!(active.typst, saved.typst);
    }

    fn settings_harness(mut window: SettingsWindow) -> Harness<'static, SettingsWindow> {
        let context = egui::Context::default();
        if window.input.is_none() {
            window.synchronize(input(&context), &FontCatalog::default());
        }
        window.synchronize_status(status());
        let captures = CaptureController::disabled_for_tests();
        let mut harness = Harness::builder()
            .with_size(Vec2::new(700.0, 3000.0))
            .build_ui_state(
                move |ui, window: &mut SettingsWindow| {
                    window.prepare_keyboard(ui.ctx());
                    if window.close_requested {
                        return;
                    }
                    let actions = window.paint(ui, &captures, &mut false);
                    window.text_input_focused = ui.ctx().text_edit_focused();
                    window.accept_actions(actions);
                    window.consume_shortcuts(ui.ctx(), &captures);
                },
                window,
            );
        theme::configure_editor_fonts(
            &harness.ctx,
            Default::default(),
            Default::default(),
            false,
            400,
            400,
            None,
        );
        harness.run_steps(2);
        harness
    }

    fn input(context: &egui::Context) -> SettingsWindowInput {
        use crate::toolchain::{ToolKind, ToolOrigin};
        SettingsWindowInput {
            visible: true,
            retain_when_closed: false,
            settings: Arc::new(AppSettings::default()),
            theme_override: None,
            snapshot_scene: None,
            font_catalog_revision: 1,
            font_catalog_scanning: false,
            font_configuration: theme::FontConfiguration {
                custom_ui_loaded: false,
                custom_editor_loaded: false,
                weighted_ui_loaded: false,
                ui_weight_support: None,
                code_weight_support: None,
                editor_weight_support: theme::FontWeightSupport::Discrete {
                    values: vec![400],
                    default: 400,
                },
            },
            typst_tool: ToolResolution {
                bundled_program: None,
                command: Default::default(),
                kind: ToolKind::Typst,
                program: "typst".into(),
                origin: ToolOrigin::Bundled,
                fallback_reason: None,
            },
            tex_tools: crate::tex::tools::TexTools::resolve(
                &crate::tex::settings::TexSettings::default(),
            ),
            tinymist_tool: ToolResolution {
                bundled_program: None,
                command: Default::default(),
                kind: ToolKind::Tinymist,
                program: "tinymist".into(),
                origin: ToolOrigin::Bundled,
                fallback_reason: None,
            },
            project_root: ".".into(),
            appearance: egui::Theme::Dark,
            style: context.style_of(egui::Theme::Dark),
        }
    }

    fn status() -> SettingsStatus {
        SettingsStatus {
            spelling_words: Arc::from([]),
            resource_repair_component: None,
            resource_repair_busy: false,
            resource_repair_status: None,
            backend_label: "Interactive",
            preview_failure: None,
            requested_backend: PreviewPreference::Interactive,
            interactive_active: true,
            capabilities: crate::capabilities::CapabilitySnapshot {
                editing: ServiceState::Ready("ready".into()),
                lsp: ServiceState::Ready("ready".into()),
                interactive_preview: ServiceState::Ready("ready".into()),
                pdf_generation: ServiceState::Ready("ready".into()),
                pdf_rendering: ServiceState::Ready("ready".into()),
                link_extraction: ServiceState::Ready("ready".into()),
            },
        }
    }

    #[test]
    fn settings_invalidation_reuses_catalog_and_preserves_local_state() {
        let context = egui::Context::default();
        let fonts = FontCatalog::snapshot_fixture();
        let mut window = SettingsWindow::default();
        assert!(window.synchronize(input(&context), &fonts));
        let faces = window.fonts.families().as_ptr();
        window.ui.query = "font".into();
        window.ui.staged_code_font_weight = Some(700);
        assert!(!window.synchronize(input(&context), &fonts));
        let mut changed = input(&context);
        Arc::make_mut(&mut changed.settings).line_wrap = !changed.settings.line_wrap;
        assert!(window.synchronize(changed, &fonts));
        assert_eq!(faces, window.fonts.families().as_ptr());
        assert_eq!(window.ui.query, "font");
        assert_eq!(window.ui.staged_code_font_weight, Some(700));
        let mut changed = input(&context);
        changed.appearance = egui::Theme::Light;
        changed.style = context.style_of(egui::Theme::Light);
        assert!(window.synchronize(changed, &fonts));
        assert_eq!(faces, window.fonts.families().as_ptr());
        let mut scene = input(&context);
        scene.snapshot_scene = Some(UiSnapshotScene::SettingsFontPicker);
        assert!(window.synchronize(scene, &FontCatalog::default()));
        assert!(
            window.fonts.families().is_empty(),
            "a new QA scene must replace its font fixture even at the same production revision"
        );
        let mut changed = input(&context);
        changed.font_catalog_revision += 1;
        assert!(window.synchronize(changed, &FontCatalog::default()));
        assert!(window.fonts.families().is_empty());
        window.suspend();
        assert!(
            window.synchronize(input(&context), &fonts),
            "reopening must repaint"
        );
    }

    #[test]
    fn settings_snapshot_is_shared_until_preferences_change() {
        let context = egui::Context::default();
        let mut window = SettingsWindow::default();
        let original = input(&context);
        let settings = original.settings.clone();
        window.synchronize(original, &FontCatalog::default());
        assert!(Arc::ptr_eq(&window.settings_snapshot(&settings), &settings));

        let mut changed = (*settings).clone();
        changed.line_wrap = !changed.line_wrap;
        let fresh = window.settings_snapshot(&changed);
        assert_eq!(fresh.as_ref(), &changed);
        assert!(!Arc::ptr_eq(&fresh, &settings));
    }

    #[test]
    fn settings_live_status_only_invalidates_its_visible_section() {
        let mut window = SettingsWindow::default();
        let mut latest = status();
        assert!(!window.synchronize_status(latest.clone()));

        latest.capabilities.lsp = ServiceState::Failed("offline".into());
        assert!(!window.synchronize_status(latest.clone()));
        assert_eq!(window.status.as_ref(), Some(&latest));

        window.ui.category = SettingsSection::TypstTools;
        latest.capabilities.lsp = ServiceState::Ready("ready".into());
        assert!(window.synchronize_status(latest.clone()));
        latest.backend_label = "PDFium";
        assert!(!window.synchronize_status(latest.clone()));

        window.ui.category = SettingsSection::Preview;
        latest.interactive_active = false;
        assert!(window.synchronize_status(latest.clone()));

        window.ui.category = SettingsSection::Grammar;
        assert!(window.shows_spelling_words());
        latest.spelling_words = Arc::from(["Example".to_owned()]);
        assert!(window.synchronize_status(latest.clone()));

        window.ui.mode = SettingsMode::Json;
        assert!(!window.shows_spelling_words());
        latest.spelling_words = Arc::from([]);
        assert!(!window.synchronize_status(latest));
    }

    #[test]
    fn settings_mailbox_coalesces_edits_and_preserves_concurrent_changes() {
        let context = egui::Context::default();
        let mut window = SettingsWindow::default();
        window.synchronize(input(&context), &FontCatalog::default());
        let mut current = AppSettings::default();
        current
            .last_opened_files
            .insert("project".into(), "new.typ".into());
        current.hover_delay_ms = 123;
        current.tinymist_configuration["formatterPrintWidth"] = serde_json::json!(100);
        for value in [1000, 1100, 1200] {
            let mut settings = (*window.input.as_ref().unwrap().settings).clone();
            settings.auto_save_delay_ms = value;
            assert!(window.accept_actions(vec![SettingsAction::Update(Box::new(settings))]));
        }
        assert_eq!(window.edit.as_ref().unwrap().0.auto_save_delay_ms, 750);
        let (actions, close) = window.take_actions(&mut current);
        assert!(actions.is_empty() && !close && window.edit.is_none());
        assert_eq!(current.auto_save_delay_ms, 1200);
        assert_eq!(current.hover_delay_ms, 123);
        assert_eq!(current.tinymist_configuration["formatterPrintWidth"], 100);
        assert_eq!(current.last_opened_files["project"], "new.typ");
        // A child can cancel an edit before the owner runs at all.
        let base = (*window.input.as_ref().unwrap().settings).clone();
        let mut edited = base.clone();
        edited.theme_invert = true;
        window.accept_actions(vec![SettingsAction::Update(Box::new(edited))]);
        window.accept_actions(vec![SettingsAction::Update(Box::new(base))]);
        window.ui.staged_ui_font_weight = Some(700);
        window.close_requested = true;
        window.accept_actions(vec![
            SettingsAction::ShowShortcuts,
            SettingsAction::RefreshTools,
        ]);
        let (actions, close) = window.take_actions(&mut current);
        assert!(!current.theme_invert);
        assert!(close && window.ui.staged_ui_font_weight.is_none());
        assert!(matches!(
            actions.as_slice(),
            [SettingsAction::ShowShortcuts, SettingsAction::RefreshTools]
        ));
        let (actions, close) = window.take_actions(&mut current);
        assert!(actions.is_empty() && !close);
    }

    #[test]
    fn settings_native_scroll_and_parent_frames_are_independent() {
        let context = egui::Context::default();
        context.set_embed_viewports(false);
        let window = Arc::new(Mutex::new(SettingsWindow::default()));
        let captures = CaptureController::disabled_for_tests();
        let child = scoped_child_viewport_id(&context, "tiptoptyp-settings");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        context.set_request_repaint_callback(move |request| {
            recorded.lock().unwrap().push(request.viewport_id)
        });
        let register = |status: SettingsStatus| {
            context.run_ui(egui::RawInput::default(), |ui| {
                SettingsWindow::show(
                    &window,
                    ui.ctx(),
                    &captures,
                    input(ui.ctx()),
                    status.clone(),
                    &FontCatalog::default(),
                );
            })
        };
        let output = register(status());
        assert!(output.viewport_output[&child].class == egui::ViewportClass::Deferred);
        let callback = output.viewport_output[&child]
            .viewport_ui_cb
            .clone()
            .unwrap();
        output.drop_without_applying_deltas();
        let paint_child = |frame: u32, events: Vec<egui::Event>, close: bool| {
            let mut raw = egui::RawInput {
                viewport_id: child,
                time: Some(f64::from(frame) / 60.0),
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 500.0))),
                ..Default::default()
            };
            raw.viewports.insert(
                child,
                egui::ViewportInfo {
                    parent: Some(egui::ViewportId::ROOT),
                    focused: Some(true),
                    events: if close {
                        vec![egui::ViewportEvent::Close]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                },
            );
            context
                .run_ui(raw, |ui| callback(ui))
                .drop_without_applying_deltas();
        };
        for frame in 0..10 {
            paint_child(frame, vec![], false);
        }
        let root_frames = context.cumulative_frame_nr_for(egui::ViewportId::ROOT);
        requests.lock().unwrap().clear();
        for frame in 10..30 {
            paint_child(
                frame,
                vec![
                    egui::Event::PointerMoved(Pos2::new(350.0, 250.0)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        phase: egui::TouchPhase::Move,
                        delta: Vec2::new(0.0, -20.0),
                        modifiers: Modifiers::NONE,
                    },
                ],
                false,
            );
        }
        assert_eq!(
            context.cumulative_frame_nr_for(egui::ViewportId::ROOT),
            root_frames
        );
        assert!(
            !requests.lock().unwrap().contains(&egui::ViewportId::ROOT),
            "scrolling must not wake the editor"
        );
        let child_frames = context.cumulative_frame_nr_for(child);
        requests.lock().unwrap().clear();
        for i in 0..10 {
            let mut latest = status();
            latest.preview_failure = Some(format!("Preview update {i}"));
            register(latest).drop_without_applying_deltas();
        }
        assert_eq!(
            context.cumulative_frame_nr_for(child),
            child_frames,
            "editor frames must not paint Settings"
        );
        assert!(
            !requests.lock().unwrap().contains(&child),
            "changing preview status must not schedule an Appearance repaint"
        );
        assert!(window.lock().unwrap().edit.is_none());
        requests.lock().unwrap().clear();
        paint_child(31, vec![], true);
        assert!(window.lock().unwrap().close_requested);
        assert!(
            requests.lock().unwrap().contains(&egui::ViewportId::ROOT),
            "native close must notify the owner"
        );
    }
}

#[derive(Default)]
pub(super) struct SettingsWindow {
    pub(super) ui: SettingsUiState,
    input: Option<SettingsWindowInput>,
    status: Option<SettingsStatus>,
    spelling_sources: Vec<(DocumentKey, u64, u64)>,
    pub(super) spelling_words: Arc<[String]>,
    fonts: FontCatalog,
    // Coalesce rapid slider changes, but retain the first base for a three-way
    // merge. A sibling window or document history may change before delivery.
    edit: Option<(Arc<AppSettings>, Arc<AppSettings>)>,
    actions: Vec<SettingsAction>,
    close_requested: bool,
    focused: bool,
    pub(super) text_input_focused: bool,
    menu_commands: Vec<AppCommand>,
    paste_deadline: Option<f64>,
    local_events: Vec<egui::Event>,
}

impl SettingsWindow {
    pub(super) fn queue_edit_command(&mut self, command: AppCommand) -> bool {
        if self.input.is_some() && self.text_input_focused && is_widget_edit_command(command) {
            self.menu_commands.push(command);
            true
        } else {
            false
        }
    }

    pub(super) fn request_close(&mut self) {
        // Native menu commands arrive on the parent viewport. Resolve their
        // local modal owner when the Settings viewport prepares its next frame.
        self.menu_commands.push(AppCommand::CloseTab);
    }
    pub(super) fn request_search_focus(&mut self) {
        self.menu_commands.push(AppCommand::Find);
    }
    fn focus_search(&mut self) {
        self.ui.hide_help();
        self.ui.focus_search = true;
    }
    pub(super) fn has_actions(&self) -> bool {
        self.edit.is_some() || !self.actions.is_empty() || self.close_requested
    }
    pub(super) fn settings_snapshot(&self, settings: &AppSettings) -> Arc<AppSettings> {
        self.input
            .as_ref()
            .filter(|input| input.settings.as_ref() == settings)
            .map_or_else(
                || Arc::new(settings.clone()),
                |input| input.settings.clone(),
            )
    }

    fn visible_section(&self) -> Option<SettingsSection> {
        (self.ui.mode == SettingsMode::Form).then(|| {
            self.ui
                .scroll_target
                .map_or(self.ui.category, SettingsTarget::section)
        })
    }

    pub(super) fn shows_spelling_words(&self) -> bool {
        self.visible_section() == Some(SettingsSection::Grammar)
    }

    fn synchronize_status(&mut self, status: SettingsStatus) -> bool {
        let previous = self.status.as_ref();
        let repair_changed = |previous: &SettingsStatus| {
            previous.resource_repair_component != status.resource_repair_component
                || previous.resource_repair_busy != status.resource_repair_busy
                || previous.resource_repair_status != status.resource_repair_status
        };
        let changed = match self.visible_section() {
            Some(SettingsSection::Preview) => previous.is_none_or(|previous| {
                previous.backend_label != status.backend_label
                    || previous.preview_failure != status.preview_failure
                    || previous.requested_backend != status.requested_backend
                    || previous.interactive_active != status.interactive_active
            }),
            Some(SettingsSection::TypstTools | SettingsSection::TexTools) => {
                previous.is_none_or(|previous| previous.capabilities != status.capabilities)
            }
            Some(SettingsSection::Grammar) => previous.is_none_or(|previous| {
                previous.spelling_words != status.spelling_words || repair_changed(previous)
            }),
            Some(SettingsSection::Autofixing) => previous.is_none_or(repair_changed),
            _ => false,
        };
        // Keep the latest data available for local navigation without painting
        // another window every time a background build or checker changes state.
        self.status = Some(status);
        changed
    }

    fn synchronize(&mut self, input: SettingsWindowInput, fonts: &FontCatalog) -> bool {
        let changed = self.input.as_ref() != Some(&input);
        if changed {
            if self.input.as_ref().is_none_or(|old| {
                old.font_catalog_revision != input.font_catalog_revision
                    || old.snapshot_scene != input.snapshot_scene
            }) {
                // Catalogs can contain thousands of faces. Never copy them on
                // a pointer/scroll frame or on an unrelated editor update.
                // QA scene changes can substitute a fixture independently of
                // the production catalog revision.
                self.fonts = fonts.clone();
            }
            self.input = Some(input);
        }
        changed
    }

    pub(super) fn update_spelling_words(
        &mut self,
        sources: Vec<(DocumentKey, u64, u64)>,
        collect: impl FnOnce() -> Arc<[String]>,
    ) -> bool {
        if self.spelling_sources == sources {
            return false;
        }
        self.spelling_sources = sources;
        let words = collect();
        if self.spelling_words == words {
            return false;
        }
        self.spelling_words = words;
        true
    }

    fn clear_spelling_words(&mut self) {
        self.spelling_sources.clear();
        self.spelling_words = Arc::from([]);
    }

    pub(super) fn suspend(&mut self) {
        self.clear_spelling_words();
        self.input = None;
        self.status = None;
        self.focused = false;
        self.text_input_focused = false;
        self.menu_commands.clear();
        self.paste_deadline = None;
        self.local_events.clear();
    }

    pub(super) fn take_actions(
        &mut self,
        settings: &mut AppSettings,
    ) -> (Vec<SettingsAction>, bool) {
        if let Some((base, edited)) = self.edit.take() {
            settings.apply_edits(&base, Arc::unwrap_or_clone(edited));
        }
        let close = std::mem::take(&mut self.close_requested);
        if close {
            self.ui.staged_ui_font_weight = None;
            self.ui.staged_code_font_weight = None;
        }
        (std::mem::take(&mut self.actions), close)
    }

    fn accept_actions(&mut self, actions: Vec<SettingsAction>) -> bool {
        let changed = !actions.is_empty();
        for action in actions {
            if let SettingsAction::Update(edited) = action {
                let input = self.input.as_mut().expect("visible Settings input");
                let base = std::mem::replace(&mut input.settings, Arc::from(edited));
                if let Some((_, latest)) = &mut self.edit {
                    *latest = input.settings.clone();
                } else {
                    self.edit = Some((base, input.settings.clone()));
                }
            } else {
                self.actions.push(action);
            }
        }
        changed
    }

    pub(super) fn tools(tool: ToolWindow) -> Self {
        let mut window = Self::default();
        window.ui.category = tool.section();
        window.ui.detached = Some(tool);
        window
    }

    fn salt(&self) -> &'static str {
        self.ui
            .detached
            .map_or("tiptoptyp-settings", ToolWindow::salt)
    }

    pub(super) fn show(
        shared: &Arc<Mutex<Self>>,
        context: &egui::Context,
        captures: &CaptureController,
        input: SettingsWindowInput,
        status: SettingsStatus,
        fonts: &FontCatalog,
    ) {
        let child = scoped_child_viewport_id(context, shared.lock().unwrap().salt());
        let changed = {
            let mut state = shared.lock().unwrap();
            let input_changed = state.synchronize(input, fonts);
            let status_changed = state.synchronize_status(status);
            input_changed || status_changed || state.ui.scroll_target.is_some()
        };
        if changed || captures.has_pending_for("settings") {
            context.request_repaint_of(child);
        }
        Self::show_registered(shared, context, captures);
    }

    /// Re-register a retained hidden surface without rebuilding its settings,
    /// toolchain and font snapshots on every editor frame.
    pub(super) fn retain_hidden(
        shared: &Arc<Mutex<Self>>,
        context: &egui::Context,
        captures: &CaptureController,
    ) -> bool {
        {
            let mut state = shared.lock().unwrap();
            let Some(input) = state.input.as_mut() else {
                return false;
            };
            input.visible = false;
            input.retain_when_closed = true;
            if let Some(status) = state.status.as_mut() {
                status.spelling_words = Arc::default();
            }
            state.clear_spelling_words();
        }
        ChildViewHost::hide(context, "tiptoptyp-settings");
        Self::show_registered(shared, context, captures);
        true
    }

    fn show_registered(
        shared: &Arc<Mutex<Self>>,
        context: &egui::Context,
        captures: &CaptureController,
    ) {
        let state = shared.lock().unwrap();
        let input = state.input.as_ref().expect("registered Settings input");
        let appearance = input.appearance;
        let visible = input.visible;
        let style = input.style.clone();
        let narrow = matches!(
            input.snapshot_scene,
            Some(
                UiSnapshotScene::SettingsColors
                    | UiSnapshotScene::SettingsEditor
                    | UiSnapshotScene::SettingsStatus
            )
        );
        let salt = state.salt();
        let title = state
            .ui
            .detached
            .map_or("tiptoptyp Settings", |tool| tool.section().title());
        drop(state);
        let spec = ChildViewSpec::persistent(
            salt,
            title,
            [
                if narrow {
                    METRICS.chrome.settings_min_size.x
                } else {
                    METRICS.chrome.settings_width
                },
                METRICS.chrome.settings_height,
            ],
            METRICS.chrome.settings_min_size,
            if salt == "tiptoptyp-settings" {
                "settings"
            } else {
                salt
            },
        )
        .with_visible(visible)
        .with_dormant_hosting(true);
        let parent = context.viewport_id();
        let shared = shared.clone();
        let child_captures = captures.clone();
        ChildViewHost::show_deferred(
            context,
            captures,
            spec,
            appearance,
            &style,
            move |ui, input| {
                let mut state = shared.lock().unwrap();
                if state.input.is_none() || state.close_requested {
                    return;
                }
                let mut close = input.close_requested;
                let gained_focus = input.focused == Some(true) && !state.focused;
                state.focused = input.focused == Some(true);
                state.prepare_keyboard(ui.ctx());
                if state.close_requested {
                    ui.ctx().request_repaint_of(parent);
                    return;
                }
                let was_showing_spelling_words = state.shows_spelling_words();
                let actions = state.paint(ui, &child_captures, &mut close);
                let needs_spelling_words =
                    !was_showing_spelling_words && state.shows_spelling_words();
                state.text_input_focused = ui.ctx().text_edit_focused();
                let shortcut = state.consume_shortcuts(ui.ctx(), &child_captures);
                if state.accept_actions(actions)
                    || close
                    || gained_focus
                    || shortcut
                    || needs_spelling_words
                {
                    if close
                        && state
                            .input
                            .as_ref()
                            .is_some_and(|input| input.retain_when_closed)
                    {
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::CancelClose);
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Visible(false));
                    }
                    state.close_requested |= close;
                    // Search, scrolling, tooltips, picker navigation and font
                    // preview completion are all local to this child viewport.
                    ui.ctx().request_repaint_of(parent);
                }
            },
        );
    }

    fn consume_shortcuts(&mut self, context: &egui::Context, captures: &CaptureController) -> bool {
        if !context.input(|input| {
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key { pressed: true, .. }
                        | egui::Event::Copy
                        | egui::Event::Cut
                        | egui::Event::Paste(_)
                )
            })
        }) {
            return false;
        }
        let shortcuts = self
            .input
            .as_ref()
            .expect("visible Settings input")
            .settings
            .effective_shortcuts();
        if super::tool_reference::consume_shortcuts(context, &shortcuts) {
            return true;
        }
        let mut owner_changed = false;
        let mut focus_search = false;
        let mut minimize = false;
        let mut fullscreen = false;
        let mut capture_ui = false;
        context.input_mut(|input| {
            input.events.retain(|event| {
                if self.local_events.contains(event) {
                    return false;
                }
                let action = match event {
                    egui::Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        ..
                    } => shortcuts.action_for_key_event(*key, *modifiers),
                    _ => None,
                };
                match action {
                    Some(ShortcutAction::CloseTab | ShortcutAction::CloseWindow) => {
                        self.close_requested = true;
                        owner_changed = true;
                    }
                    Some(ShortcutAction::Find | ShortcutAction::FindReplace) => {
                        self.ui.hide_help();
                        focus_search = true;
                    }
                    Some(ShortcutAction::KeyboardShortcuts) => {
                        self.actions.push(SettingsAction::ShowShortcuts);
                        owner_changed = true;
                    }
                    Some(ShortcutAction::Minimize) => minimize = true,
                    Some(ShortcutAction::ToggleFullscreen) => fullscreen = true,
                    Some(ShortcutAction::CaptureUi) => capture_ui = true,
                    _ => {}
                }
                // TextEdit has already handled its own input. No app shortcut
                // is allowed to escape this focused native viewport.
                !matches!(
                    event,
                    egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)
                ) && action.is_none()
            });
        });
        if focus_search {
            self.focus_search();
            context.request_repaint();
        }
        if minimize {
            context.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        if fullscreen {
            let active = context
                .input(|input| input.viewport().fullscreen)
                .unwrap_or(false);
            context.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!active));
        }
        if capture_ui {
            captures.queue_for_viewport(context.viewport_id());
        }
        owner_changed
    }

    fn prepare_keyboard(&mut self, context: &egui::Context) {
        self.local_events.clear();
        let has_events = context.input(|input| {
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key { .. }
                        | egui::Event::Copy
                        | egui::Event::Cut
                        | egui::Event::Paste(_)
                )
            })
        });
        if has_events {
            let shortcuts = self
                .input
                .as_ref()
                .expect("visible Settings input")
                .settings
                .effective_shortcuts();
            let now = context.input(|input| input.time);
            let allow_paste = self.paste_deadline.is_some_and(|deadline| now <= deadline);
            if context.input_mut(|input| {
                normalize_text_edit_shortcut_events(input, &shortcuts, allow_paste)
            }) || !allow_paste
            {
                self.paste_deadline = None;
            }
            if self.text_input_focused {
                let mut request_paste = false;
                // A child key belongs at its current position among native text
                // chunks. Only older parent menu commands are prepended below.
                context.input_mut(|input| {
                    input.events.retain_mut(|event| {
                        let command = match event {
                            egui::Event::Key {
                                key,
                                modifiers,
                                pressed: true,
                                ..
                            } => match shortcuts.action_for_key_event(*key, *modifiers) {
                                Some(ShortcutAction::Cut) => Some(AppCommand::Cut),
                                Some(ShortcutAction::Copy) => Some(AppCommand::Copy),
                                Some(ShortcutAction::Paste) => Some(AppCommand::Paste),
                                Some(ShortcutAction::Undo) => Some(AppCommand::Undo),
                                Some(ShortcutAction::Redo) => Some(AppCommand::Redo),
                                Some(ShortcutAction::SelectAll) => Some(AppCommand::SelectAll),
                                _ => None,
                            },
                            _ => None,
                        };
                        let Some(command) = command else {
                            return true;
                        };
                        if command == AppCommand::Paste {
                            request_paste = true;
                            return false;
                        }
                        if let Some(normalized) = settings_edit_event(command) {
                            self.local_events.push(normalized.clone());
                            *event = normalized;
                        }
                        true
                    });
                });
                if request_paste {
                    self.paste_deadline = Some(now + 1.0);
                    context.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }
            }
        }
        let mut events = Vec::new();
        for command in std::mem::take(&mut self.menu_commands) {
            match command {
                AppCommand::CloseTab => {
                    if super::tool_reference::is_open(context) {
                        super::tool_reference::close(context);
                    } else {
                        self.close_requested = true;
                    }
                    continue;
                }
                AppCommand::Find | AppCommand::FindReplace => {
                    if !super::tool_reference::is_open(context) {
                        self.focus_search();
                    }
                    continue;
                }
                _ => {}
            }
            if command == AppCommand::Paste {
                self.paste_deadline = Some(context.input(|input| input.time) + 1.0);
                context.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
            if let Some(event) = settings_edit_event(command) {
                self.local_events.push(event.clone());
                events.push(event);
            }
        }
        crate::child_view::deliver_queued_edit_events(context, &mut events);
    }

    fn paint(
        &mut self,
        ui: &mut egui::Ui,
        captures: &CaptureController,
        close: &mut bool,
    ) -> Vec<SettingsAction> {
        theme::apply_compact_tool_spacing(ui);
        let settings_tooltip_id = settings_hover_tooltip_id(ui.ctx());
        ui.ctx()
            .data_mut(|data| data.remove::<HoverTooltipOverlay>(settings_tooltip_id));
        ui.painter()
            .rect_filled(ui.max_rect(), 0.0, ui.visuals().panel_fill);
        let title_rect = Rect::from_min_size(
            ui.max_rect().min,
            egui::vec2(ui.max_rect().width(), METRICS.chrome.toolbar_height),
        );
        let drag = ui.interact(
            title_rect,
            ui.id().with("settings-window-drag"),
            Sense::drag(),
        );
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        egui::Panel::top("settings-titlebar")
            .exact_size(METRICS.chrome.toolbar_height)
            .frame(theme::settings_title_frame(ui.style()))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    #[cfg(target_os = "macos")]
                    theme::reserve_window_controls(ui);
                    crate::window_logo::show(ui, captures);
                    ui.label(
                        RichText::new(
                            self.ui
                                .detached
                                .map_or("Settings", |tool| tool.section().title()),
                        )
                        .strong(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        #[cfg(not(target_os = "macos"))]
                        {
                            if icon_button(ui, UiIcon::Close, "Close Settings").clicked() {
                                *close = true;
                            }
                            if icon_button(ui, UiIcon::Maximize, "Maximize Settings").clicked() {
                                let maximized = ui
                                    .ctx()
                                    .input(|input| input.viewport().maximized)
                                    .unwrap_or(false);
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(
                                    !maximized,
                                ));
                            }
                        }
                        let help = ui.add(egui::Button::new("Help").selected(self.ui.shows_help()));
                        help.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Help & tips")
                        });
                        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                        crate::desktop_test::observe("settings.help", &help);
                        if help.clicked() {
                            if self.ui.shows_help() {
                                self.ui.hide_help();
                            } else {
                                self.ui.open_help();
                            }
                        }
                        let label = if self.ui.shows_json() {
                            "Show settings form"
                        } else {
                            "Edit settings as JSON"
                        };
                        let json = ui.add(
                            egui::Button::new(RichText::new("{}").monospace())
                                .selected(self.ui.shows_json()),
                        );
                        json.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                json.enabled(),
                                label,
                            )
                        });
                        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                        crate::desktop_test::observe("settings.json.mode", &json);
                        if json.clicked() {
                            self.ui
                                .toggle_mode(super::settings_panel::SettingsMode::Json);
                        }
                    });
                });
            });
        // On macOS close comes from native chrome, not an egui button.
        let _ = close;
        let input = self.input.as_ref().expect("visible Settings input");
        let mut actions = Vec::new();
        egui::CentralPanel::default()
            .frame(theme::settings_content_frame(ui.style()))
            .show(ui, |ui| {
                SettingsPanel {
                    state: &mut self.ui,
                    settings: &input.settings,
                    pending_settings: None,
                    theme_override: input.theme_override.as_ref(),
                    snapshot_scene: input.snapshot_scene,
                    font_catalog: &self.fonts,
                    font_catalog_scanning: input.font_catalog_scanning,
                    font_configuration: &input.font_configuration,
                    typst_tool: &input.typst_tool,
                    tinymist_tool: &input.tinymist_tool,
                    tex_tools: &input.tex_tools,
                    status: self
                        .status
                        .as_ref()
                        .expect("visible Settings status")
                        .clone(),
                    project_root: &input.project_root,
                    captures,
                    actions: &mut actions,
                }
                .show(ui)
            });
        if input.snapshot_scene == Some(UiSnapshotScene::SettingsTooltip) {
            show_local_tooltip_card(
                ui.ctx(),
                Pos2::new(
                    theme::SPACE.content * 2.0,
                    METRICS.chrome.toolbar_height + theme::SPACE.content * 2.0,
                ),
                LUMINOSITY_HINT,
                1.0,
            );
        } else if let Some(tooltip) = ui
            .ctx()
            .data(|data| data.get_temp::<HoverTooltipOverlay>(settings_tooltip_id))
        {
            show_local_tooltip_card(ui.ctx(), tooltip.anchor, &tooltip.detail, tooltip.opacity);
        }
        actions
    }
}

fn settings_edit_event(command: AppCommand) -> Option<egui::Event> {
    match command {
        AppCommand::Cut => Some(egui::Event::Cut),
        AppCommand::Copy => Some(egui::Event::Copy),
        AppCommand::Undo | AppCommand::Redo | AppCommand::SelectAll => {
            standard_text_edit_shortcut(command).map(|shortcut| egui::Event::Key {
                key: shortcut.logical_key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: shortcut.modifiers,
            })
        }
        _ => None,
    }
}

pub(super) fn is_widget_edit_command(command: AppCommand) -> bool {
    matches!(
        command,
        AppCommand::Cut
            | AppCommand::Copy
            | AppCommand::Paste
            | AppCommand::Undo
            | AppCommand::Redo
            | AppCommand::SelectAll
    )
}
