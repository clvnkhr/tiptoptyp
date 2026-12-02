//! Dispatch a single TeX autofix from an owned keyboard popup.
use super::*;
use crate::tex::autofix::Rule;
use egui::Key;

const OVERLAY: &str = "tiptoptyp-popup-overlay";
pub(super) const SIZE: Vec2 = egui::vec2(880.0, 358.0);

const RULE_KEYS: &[(Key, Rule)] = &[
    (Key::R, Rule::ReferenceTies),
    (Key::C, Rule::CitationTies),
    (Key::P, Rule::DisplayMathParagraphs),
    (Key::K, Rule::BlankLinesInKeyValues),
    (Key::F, Rule::DeprecatedCommands),
    (Key::S, Rule::PrimitiveScripts),
    (Key::D, Rule::DollarDisplayMath),
    (Key::T, Rule::TextEllipses),
    (Key::M, Rule::MathEllipses),
    (Key::B, Rule::RedundantScriptBraces),
    (Key::L, Rule::SwallowedSpaces),
    (Key::W, Rule::SpaceBeforeCommands),
    (Key::A, Rule::AbbreviationSpacing),
    (Key::Q, Rule::StraightQuotes),
    (Key::N, Rule::NumberRangeDashes),
    (Key::X, Rule::MultiplicationSigns),
    (Key::O, Rule::MathOperatorNames),
    (Key::E, Rule::ExtraMathLinebreaks),
    (Key::I, Rule::LabelPositions),
    (Key::V, Rule::ObsoleteEnvironments),
    (Key::U, Rule::DeprecatedSuppressions),
];

#[derive(Clone, Copy, Debug)]
pub(super) struct Panel {
    tab: u64,
    document: DocumentKey,
    focus: Option<egui::Id>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Apply(Rule),
    Dismiss,
}

fn keyboard_choice(events: &[egui::Event], shortcuts: &ShortcutBindings) -> Option<Choice> {
    events.iter().find_map(|event| {
        let egui::Event::Key {
            key,
            pressed: true,
            repeat: false,
            modifiers,
            ..
        } = event
        else {
            return None;
        };
        if shortcuts.action_for_key_event(*key, *modifiers) == Some(ShortcutAction::TexQuickFix)
            || (*key == Key::Escape && !modifiers.any())
        {
            return Some(Choice::Dismiss);
        }
        if modifiers.any() {
            return None;
        }
        RULE_KEYS
            .iter()
            .find_map(|(shortcut, rule)| (shortcut == key).then_some(Choice::Apply(*rule)))
    })
}

fn disabled_reason(
    rule: Rule,
    settings: &crate::tex::autofix::Settings,
    badness: bool,
) -> Option<&'static str> {
    if !rule.enabled(settings) {
        Some("Enable this rule in Settings → Autofixing")
    } else if rule.requires_badness() && !badness {
        Some("Enable or install Badness in Settings → Tools")
    } else {
        None
    }
}

pub(super) fn show(
    ui: &mut egui::Ui,
    settings: &crate::tex::autofix::Settings,
    badness: bool,
    shortcuts: &ShortcutBindings,
) -> Option<Choice> {
    ui.heading("TeX Quick Fix");
    let mut choice = ui.input(|input| keyboard_choice(&input.events, shortcuts));
    if choice.is_some_and(|choice| {
        matches!(choice, Choice::Apply(rule)
        if disabled_reason(rule, settings, badness).is_some())
    }) {
        choice = None;
    }

    let wide = ui.available_width() >= 780.0;
    let mut paint_rules = |ui: &mut egui::Ui, rows: &[(Key, Rule)]| {
        ui.spacing_mut().item_spacing.y = theme::SPACE.small;
        for &(key, rule) in rows {
            let reason = disabled_reason(rule, settings, badness);
            let button = egui::Button::new(rule.label())
                .shortcut_text(key.name())
                .frame_when_inactive(false)
                .wrap()
                .min_size(egui::vec2(ui.available_width(), METRICS.menu.row_height));
            let response = ui.add_enabled(reason.is_none(), button);
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            if ui.is_rect_visible(response.rect) {
                crate::desktop_test::observe(&format!("tex_quick_fix.{}", rule.id()), &response);
            }
            if response.clicked() && choice.is_none() {
                choice = Some(Choice::Apply(rule));
            }
            if let Some(reason) = reason {
                response.on_disabled_hover_text(reason);
            } else {
                response.on_hover_text(rule.description());
            }
        }
    };
    if wide {
        let (left, right) = RULE_KEYS.split_at(RULE_KEYS.len().div_ceil(2));
        ui.columns(2, |columns| {
            paint_rules(&mut columns[0], left);
            paint_rules(&mut columns[1], right);
        });
    } else {
        paint_rules(ui, RULE_KEYS);
    }
    choice
}

impl EditorApp {
    pub(super) fn tex_quick_fix_panel(&self) -> Option<Panel> {
        match self.app_popup.as_ref() {
            Some(AppPopup::TexQuickFix { panel, .. }) => Some(*panel),
            _ => None,
        }
    }

    pub(super) fn tex_quick_fix_available(&self) -> bool {
        self.document().kind() == DocumentKind::Tex
            && !self.source_edit_blocked()
            && !self.document_flow_busy()
            && !self.process_close_pending()
            && !self.autofix.busy()
    }

    pub(super) fn tex_quick_fix_current(&self, panel: Panel) -> bool {
        self.tabs.active_id() == Some(panel.tab)
            && self.document().key() == panel.document
            && self.tex_quick_fix_available()
    }

    pub(super) fn open_tex_quick_fix(&mut self, context: &egui::Context) {
        if !self.tex_quick_fix_available()
            || self.workspace_chooser_visible
            || self.typst_overrides_visible
        {
            return;
        }
        let Some(tab) = self.tabs.active_id() else {
            return;
        };
        let panel = Panel {
            tab,
            document: self.document().key(),
            focus: context.memory(|memory| memory.focused()),
        };
        let anchor = egui::pos2(
            (context.content_rect().width() - SIZE.x) * 0.5,
            METRICS.chrome.toolbar_height + 16.0,
        );
        self.editor_completion = None;
        self.clear_editor_hover();
        self.clear_asset_hover();
        self.open_app_popup(AppPopup::TexQuickFix { anchor, panel });
        ChildViewHost::request_focus_on_show(context, OVERLAY);
    }

    pub(super) fn close_tex_quick_fix(
        &mut self,
        panel: Panel,
        context: &egui::Context,
        restore_focus: bool,
    ) {
        self.close_app_popup();
        if restore_focus {
            if let Some(focus) = panel.focus {
                context.memory_mut(|memory| memory.request_focus(focus));
            }
            crate::window_host::return_focus(context);
        }
    }

    pub(super) fn run_tex_quick_fix(&mut self, panel: Panel, rule: Rule, context: &egui::Context) {
        if self.tex_quick_fix_current(panel)
            && disabled_reason(
                rule,
                &self.settings.autofix,
                self.tex_tools.badness.is_available(),
            )
            .is_none()
        {
            self.begin_autofix_rule(rule, context);
        }
    }

    pub(super) fn handle_tex_quick_fix_shortcuts(
        &mut self,
        context: &egui::Context,
        viewport: egui::ViewportId,
        shortcuts: &ShortcutBindings,
    ) -> bool {
        let Some(panel) = self.tex_quick_fix_panel() else {
            return false;
        };
        if !self.tex_quick_fix_current(panel) {
            self.close_tex_quick_fix(panel, context, false);
            return false;
        }
        handle_window_management_shortcuts(context, viewport, shortcuts);
        if viewport != context.viewport_id() {
            // The child reads its keyboard events in its own paint.
            return viewport == scoped_child_viewport_id(context, OVERLAY);
        }
        if context.input(|input| input.pointer.any_pressed()) {
            self.close_tex_quick_fix(panel, context, false);
            return false;
        }
        // During the native focus handoff, keys can still arrive at the
        // source viewport. Give them the same meaning as in the popup.
        let choice = context.input_mut(|input| {
            let choice = keyboard_choice(&input.events, shortcuts);
            input.events.retain(|event| {
                !matches!(
                    event,
                    egui::Event::Key { .. }
                        | egui::Event::Text(_)
                        | egui::Event::Ime(_)
                        | egui::Event::Paste(_)
                        | egui::Event::Cut
                        | egui::Event::Copy
                )
            });
            choice
        });
        match choice {
            Some(Choice::Dismiss) => self.close_tex_quick_fix(panel, context, true),
            Some(Choice::Apply(rule))
                if disabled_reason(
                    rule,
                    &self.settings.autofix,
                    self.tex_tools.badness.is_available(),
                )
                .is_none() =>
            {
                self.close_tex_quick_fix(panel, context, true);
                self.run_tex_quick_fix(panel, rule, context);
            }
            _ => {}
        }
        true
    }

    pub(super) fn tex_quick_fix_native_command(
        &mut self,
        command: AppCommand,
        context: &egui::Context,
    ) -> bool {
        let Some(panel) = self.tex_quick_fix_panel() else {
            return false;
        };
        let focused = focused_input_viewport(context);
        if focused != context.viewport_id() && focused != scoped_child_viewport_id(context, OVERLAY)
        {
            return false;
        }
        if matches!(command, AppCommand::TexQuickFix | AppCommand::CloseTab) {
            self.close_tex_quick_fix(panel, context, true);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{
        Harness,
        kittest::{NodeT as _, Queryable as _},
    };

    fn key(key: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn each_rule_has_one_key_and_the_default_shortcut_is_configurable() {
        for (index, &(key, rule)) in RULE_KEYS.iter().enumerate() {
            assert!(!RULE_KEYS[..index].iter().any(|row| row.0 == key));
            assert_eq!(rule, Rule::ALL[index]);
        }
        assert_eq!(RULE_KEYS.len(), Rule::ALL.len());
        for platform in [ShortcutPlatform::MacOs, ShortcutPlatform::Other] {
            let shortcuts = ShortcutBindings::defaults(platform);
            assert!(shortcuts.conflicts().is_empty());
            assert_eq!(
                shortcuts.binding(ShortcutAction::TexQuickFix),
                Some(ShortcutChord::primary(Key::Period)),
            );
            assert_eq!(
                command_spec(AppCommand::TexQuickFix).shortcut_action,
                ShortcutAction::TexQuickFix,
            );
        }
    }

    #[test]
    fn panel_exposes_enabled_rules_and_rejects_disabled_keys() {
        let shortcuts = ShortcutBindings::defaults(ShortcutPlatform::Other);
        let settings = crate::tex::autofix::Settings {
            enabled: [Rule::ReferenceTies, Rule::DeprecatedCommands].into(),
        };
        let mut harness = Harness::builder().with_size(SIZE).build_ui_state(
            move |ui, choices: &mut Vec<Choice>| {
                if let Some(choice) = show(ui, &settings, false, &shortcuts) {
                    choices.push(choice);
                }
            },
            Vec::new(),
        );
        let reference = format!("{} R", Rule::ReferenceTies.label());
        let citation = format!("{} C", Rule::CitationTies.label());
        let deprecated = format!("{} F", Rule::DeprecatedCommands.label());
        assert!(
            !harness
                .get_by_label(&reference)
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            harness
                .get_by_label(&citation)
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            harness
                .get_by_label(&deprecated)
                .accesskit_node()
                .is_disabled()
        );
        for unavailable in [Key::C, Key::F] {
            harness.key_press(unavailable);
            harness.run();
        }
        assert!(harness.state().is_empty());
        harness.key_press(Key::R);
        harness.run();
        assert_eq!(harness.state(), &[Choice::Apply(Rule::ReferenceTies)]);
        harness.get_by_label(&reference).click();
        harness.run();
        harness.key_press(Key::Escape);
        harness.run();
        assert_eq!(
            harness.state(),
            &[
                Choice::Apply(Rule::ReferenceTies),
                Choice::Apply(Rule::ReferenceTies),
                Choice::Dismiss
            ],
        );
    }

    #[test]
    fn opening_and_applying_one_rule_keeps_other_fixes_and_rejects_stale_selections() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        let source = "See  \\ref{x}.\n\\[\nx+y\n\n\\]\n";
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            root.path().join("fix.tex"),
            DocumentKind::Tex,
            None,
        );
        app.document_mut().set_history_reset(false);
        app.settings.auto_save = false;
        app.settings.autofix.enabled = [Rule::ReferenceTies, Rule::DisplayMathParagraphs].into();
        let chord = app
            .settings
            .effective_shortcuts()
            .egui(ShortcutAction::TexQuickFix)
            .unwrap();
        let route = |app: &mut EditorApp, events| {
            context
                .run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        app.handle_shortcuts(ui.ctx(), None);
                    },
                )
                .drop_without_applying_deltas();
        };
        route(&mut app, vec![key(chord.logical_key, chord.modifiers)]);
        let panel = app.tex_quick_fix_panel().unwrap();
        let ordinary_text = egui::Event::Text("r".into());
        route(&mut app, vec![key(Key::R, Modifiers::NONE), ordinary_text]);
        assert!(app.tex_quick_fix_panel().is_none());
        app.autofix.wait_until_ready_for_test().unwrap();
        app.update_autofix(&context);
        assert_eq!(app.document().source(), &source.replace("See  ", "See~"));
        assert_eq!(
            app.status_message(Instant::now()).0,
            "Applied 1 TeX autofix · Non-breaking spaces before references"
        );
        app.run_tex_quick_fix(panel, Rule::DisplayMathParagraphs, &context);
        assert!(!app.autofix.busy());
        app.document_mut()
            .history_step(false, CCursorRange::default())
            .unwrap();
        assert_eq!(app.document().source(), source);
    }
}
