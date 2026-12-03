//! Dispatch a single TeX autofix from an owned keyboard popup.
use super::{tex_refactor::Operation, *};
use crate::{math_conversion, tex::autofix::Rule};
use egui::Key;
use std::sync::atomic::{AtomicBool, Ordering};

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

const REFACTOR_KEYS: &[(Key, Operation)] = &[
    (Key::Num1, Operation::Inline),
    (Key::Num2, Operation::InlineAll),
    (Key::Num3, Operation::Extract),
    (Key::Num4, Operation::ToggleArrow),
    (Key::Num5, Operation::AddLabel),
    (Key::Num6, Operation::ConvertReference),
    (Key::Num7, Operation::UnusedLabels),
    (Key::Num8, Operation::UnnumberUnused),
    (Key::Num9, Operation::AddLabels),
];
const MATH_KEY: Key = Key::Num0;
const MATH_CHOICE_KEYS: [Key; 8] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
];

#[derive(Clone, Copy, Debug)]
pub(super) struct Panel {
    tab: u64,
    document: DocumentKey,
    generation: u64,
    focus: Option<egui::Id>,
}

#[derive(Clone, Debug)]
pub(super) enum Action {
    Autofix(Rule),
    Refactor(tex_refactor::Target, Operation),
    Math(math_conversion::Target, &'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Autofix(Rule),
    Refactor(Operation),
    OpenMath,
    Math(&'static str),
    Back,
    Dismiss,
}

pub(super) enum Outcome {
    Stay,
    PageChanged,
    Apply(Action),
    Dismiss,
}

pub(super) struct Model {
    refactors: Option<(tex_refactor::Target, Vec<Operation>)>,
    availability: Availability,
    page: Page,
}

enum Page {
    Actions(Option<MathChoices>),
    Math(MathChoices),
}

struct MathChoices {
    target: math_conversion::Target,
    choices: Vec<&'static str>,
}

impl MathChoices {
    fn capture(app: &EditorApp, context: &egui::Context) -> Option<Self> {
        let caret = egui::text_edit::TextEditState::load(context, source_editor_id(context))?
            .cursor
            .char_range()?
            .primary
            .index
            .0;
        let document = app.document();
        let target = math_conversion::Target::at(document.source(), caret, document.kind())?
            .bind_document(document.key());
        let choices: Vec<_> = target
            .choices()
            .iter()
            .copied()
            .filter(|choice| {
                target
                    .replacement(choice)
                    .is_some_and(|text| text != target.original)
            })
            .collect();
        (!choices.is_empty()).then_some(Self { target, choices })
    }

    fn rows(&self) -> impl Iterator<Item = (Key, &'static str)> + '_ {
        MATH_CHOICE_KEYS
            .into_iter()
            .zip(self.choices.iter().copied())
    }
}

enum Availability {
    Checking(Scan),
    Ready(Findings),
}

struct Scan {
    cancel: Arc<AtomicBool>,
    job: LatestJob<Findings>,
}

#[derive(Default)]
struct Findings {
    rules: std::collections::BTreeSet<Rule>,
    warning: Option<String>,
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl Model {
    fn new(app: &EditorApp, context: &egui::Context, tab: u64) -> Self {
        let refactors = app.tex_refactor_target_at_cursor(context).map(|target| {
            let operations = app.tex_refactor_actions(&target);
            (target, operations)
        });
        let page = Page::Actions(MathChoices::capture(app, context));
        let tool = app
            .tex_tools
            .badness
            .is_available()
            .then(|| app.tex_tools.badness.clone());
        let mut settings = app.settings.autofix.clone();
        settings
            .enabled
            .retain(|rule| !rule.requires_badness() || tool.is_some());
        if settings.enabled.is_empty() {
            return Self {
                refactors,
                availability: Availability::Ready(Findings::default()),
                page,
            };
        }
        let markers = app.settings.comment_controls.clone();
        let source = app.document().snapshot().shared_source();
        let root = app
            .tab_workspace(tab)
            .unwrap_or(&app.workspace_root)
            .to_owned();
        let cancel = Arc::<AtomicBool>::default();
        let cancelled = cancel.clone();
        let mut job = LatestJob::default();
        let availability = match job.start_and_repaint("TeX Quick Fix", context, move || {
            let plan = crate::tex::autofix::compute(
                &source,
                &settings,
                &markers,
                &root,
                tool.as_ref(),
                &cancelled,
            )?;
            Ok(Findings {
                rules: plan.edits.iter().map(|edit| edit.rule).collect(),
                warning: plan.warning,
            })
        }) {
            Ok(()) => Availability::Checking(Scan { cancel, job }),
            Err(warning) => Availability::Ready(Findings {
                warning: Some(warning),
                ..Findings::default()
            }),
        };
        Self {
            refactors,
            availability,
            page,
        }
    }

    pub(super) fn poll(&mut self) {
        if let Availability::Checking(scan) = &mut self.availability {
            self.availability = match scan.job.poll() {
                LatestJobPoll::Ready(findings) => Availability::Ready(findings),
                LatestJobPoll::Failed(warning) => Availability::Ready(Findings {
                    warning: Some(warning),
                    ..Findings::default()
                }),
                LatestJobPoll::Idle | LatestJobPoll::Pending => return,
            };
        }
    }

    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn checking(&self) -> bool {
        matches!(self.availability, Availability::Checking(_))
    }

    fn applicable(&self, rule: Rule) -> bool {
        matches!(&self.availability, Availability::Ready(findings) if findings.rules.contains(&rule))
    }

    fn admit(&self, choice: Choice) -> Option<Action> {
        match (&self.page, choice) {
            (Page::Actions(_), Choice::Autofix(rule)) if self.applicable(rule) => {
                Some(Action::Autofix(rule))
            }
            (Page::Actions(_), Choice::Refactor(operation)) => {
                let (target, operations) = self.refactors.as_ref()?;
                operations
                    .contains(&operation)
                    .then(|| Action::Refactor(target.clone(), operation))
            }
            (Page::Math(math), Choice::Math(choice)) => math
                .choices
                .contains(&choice)
                .then(|| Action::Math(math.target.clone(), choice)),
            _ => None,
        }
    }

    pub(super) fn choose(&mut self, choice: Choice) -> Outcome {
        if choice == Choice::Dismiss {
            return Outcome::Dismiss;
        }
        let page = std::mem::replace(&mut self.page, Page::Actions(None));
        self.page = match (page, choice) {
            (Page::Actions(Some(math)), Choice::OpenMath) => Page::Math(math),
            (Page::Math(math), Choice::Back) => Page::Actions(Some(math)),
            (page, _) => {
                self.page = page;
                return self.admit(choice).map_or(Outcome::Stay, Outcome::Apply);
            }
        };
        Outcome::PageChanged
    }

    fn keyboard_choice(
        &self,
        events: &[egui::Event],
        shortcuts: &ShortcutBindings,
    ) -> Option<Choice> {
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
            {
                return Some(Choice::Dismiss);
            }
            if modifiers.any() {
                return None;
            }
            if *key == Key::Escape {
                return Some(match &self.page {
                    Page::Actions(_) => Choice::Dismiss,
                    Page::Math(_) => Choice::Back,
                });
            }
            match &self.page {
                Page::Actions(Some(_)) if *key == MATH_KEY => Some(Choice::OpenMath),
                Page::Actions(_) => RULE_KEYS
                    .iter()
                    .find_map(|(shortcut, rule)| {
                        (*shortcut == *key && self.applicable(*rule))
                            .then_some(Choice::Autofix(*rule))
                    })
                    .or_else(|| {
                        REFACTOR_KEYS.iter().find_map(|(shortcut, operation)| {
                            let (_, actions) = self.refactors.as_ref()?;
                            (*shortcut == *key && actions.contains(operation))
                                .then_some(Choice::Refactor(*operation))
                        })
                    }),
                Page::Math(math) => math.rows().find_map(|(shortcut, choice)| {
                    (shortcut == *key).then_some(Choice::Math(choice))
                }),
            }
        })
    }
}

pub(super) fn show(
    ui: &mut egui::Ui,
    model: &Model,
    shortcuts: &ShortcutBindings,
) -> Option<Choice> {
    let mut choice = ui.input(|input| model.keyboard_choice(&input.events, shortcuts));
    ui.spacing_mut().item_spacing.y = theme::SPACE.small;
    if let Page::Math(math) = &model.page {
        ui.heading("Convert math");
        if ui.add(row(ui, "Back").shortcut_text("Esc")).clicked() && choice.is_none() {
            choice = Some(Choice::Back);
        }
        for (key, name) in math.rows() {
            let response = menu_row(ui, name, key.name());
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::observe(&format!("tex_quick_fix.math.{}", key.name()), &response);
            if response.clicked() && choice.is_none() {
                choice = Some(Choice::Math(name));
            }
        }
        return choice;
    }

    ui.heading("TeX Quick Fix");
    let has_math = matches!(model.page, Page::Actions(Some(_)));
    if has_math {
        let response = ui.add(row(ui, "Convert math…").shortcut_text(MATH_KEY.name()));
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe("tex_quick_fix.convert_math", &response);
        if response.clicked() && choice.is_none() {
            choice = Some(Choice::OpenMath);
        }
    }
    let refactors: &[_] = model.refactors.as_ref().map_or(&[], |(_, actions)| actions);
    for &(key, operation) in REFACTOR_KEYS
        .iter()
        .filter(|(_, operation)| refactors.contains(operation))
    {
        let response = ui.add(row(ui, operation.label()).shortcut_text(key.name()));
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe(&format!("tex_quick_fix.{}", operation.target()), &response);
        if response.clicked() && choice.is_none() {
            choice = Some(Choice::Refactor(operation));
        }
    }
    match &model.availability {
        Availability::Checking(_) => {
            ui.label("Checking TeX autofixes…");
        }
        Availability::Ready(findings) => {
            if findings.rules.is_empty()
                && refactors.is_empty()
                && !has_math
                && findings.warning.is_none()
            {
                ui.label("No applicable TeX fixes");
            }
            if let Some(warning) = &findings.warning {
                ui.weak(warning);
            }
        }
    }
    for &(key, rule) in RULE_KEYS.iter().filter(|(_, rule)| model.applicable(*rule)) {
        let response = ui.add(row(ui, rule.label()).shortcut_text(key.name()));
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        if ui.is_rect_visible(response.rect) {
            crate::desktop_test::observe(&format!("tex_quick_fix.{}", rule.id()), &response);
        }
        if response.clicked() && choice.is_none() {
            choice = Some(Choice::Autofix(rule));
        }
        response.on_hover_text(rule.description());
    }
    choice
}

fn row(ui: &egui::Ui, label: &'static str) -> egui::Button<'static> {
    egui::Button::new(label)
        .frame_when_inactive(false)
        .wrap()
        .min_size(egui::vec2(ui.available_width(), METRICS.menu.row_height))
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
        self.app_popup_generation == panel.generation
            && self.tabs.active_id() == Some(panel.tab)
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
            generation: self.app_popup_generation.wrapping_add(1),
            focus: context.memory(|memory| memory.focused()),
        };
        let model = Model::new(self, context, tab);
        let anchor = egui::pos2(
            (context.content_rect().width() - SIZE.x) * 0.5,
            METRICS.chrome.toolbar_height + 16.0,
        );
        self.editor_completion = None;
        self.clear_editor_hover();
        self.clear_asset_hover();
        self.open_app_popup(AppPopup::TexQuickFix {
            anchor,
            panel,
            model,
        });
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

    pub(super) fn run_tex_quick_fix(
        &mut self,
        panel: Panel,
        action: Action,
        context: &egui::Context,
    ) {
        if !self.tex_quick_fix_current(panel) {
            return;
        }
        match action {
            Action::Autofix(rule)
                if !rule.requires_badness() || self.tex_tools.badness.is_available() =>
            {
                self.begin_autofix_rule(rule, context)
            }
            Action::Autofix(_) => {}
            Action::Refactor(target, operation) => {
                self.begin_tex_refactor(target, operation, context)
            }
            Action::Math(target, choice) => self.convert_math_from_menu(target, choice, context),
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
        let Some(AppPopup::TexQuickFix { model, .. }) = &mut self.app_popup else {
            unreachable!("the admitted panel still owns its popup");
        };
        model.poll();
        let choice = context.input_mut(|input| {
            let choice = model.keyboard_choice(&input.events, shortcuts);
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
        if let Some(choice) = choice {
            match model.choose(choice) {
                Outcome::Dismiss => self.close_tex_quick_fix(panel, context, true),
                Outcome::Apply(action) => {
                    self.close_tex_quick_fix(panel, context, true);
                    self.run_tex_quick_fix(panel, action, context);
                }
                Outcome::PageChanged => {
                    context.request_repaint_of(scoped_child_viewport_id(context, OVERLAY))
                }
                Outcome::Stay => {}
            }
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
    use egui_kittest::{Harness, kittest::Queryable as _};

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
    fn quick_fix_actions_have_distinct_keys_and_configurable_open_shortcut() {
        let mut keys = std::collections::HashSet::from([MATH_KEY]);
        for (index, &(key, rule)) in RULE_KEYS.iter().enumerate() {
            assert!(keys.insert(key));
            assert_eq!(rule, Rule::ALL[index]);
        }
        assert_eq!(RULE_KEYS.len(), Rule::ALL.len());
        assert_eq!(REFACTOR_KEYS.len(), Operation::ALL.len());
        for &(key, _) in REFACTOR_KEYS {
            assert!(keys.insert(key));
        }
        for operation in Operation::ALL {
            assert_eq!(
                REFACTOR_KEYS
                    .iter()
                    .filter(|row| row.1 == operation)
                    .count(),
                1
            );
        }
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
    fn panel_shows_only_proven_fixes_and_rejects_unavailable_keys() {
        let shortcuts = ShortcutBindings::defaults(ShortcutPlatform::Other);
        let model = Model {
            refactors: None,
            availability: Availability::Ready(Findings {
                rules: [Rule::ReferenceTies].into(),
                warning: None,
            }),
            page: Page::Actions(None),
        };
        let mut harness = Harness::builder().with_size(SIZE).build_ui_state(
            move |ui, choices: &mut Vec<Choice>| {
                if let Some(choice) = show(ui, &model, &shortcuts) {
                    choices.push(choice);
                }
            },
            Vec::new(),
        );
        let reference = format!("{} R", Rule::ReferenceTies.label());
        let citation = format!("{} C", Rule::CitationTies.label());
        let deprecated = format!("{} F", Rule::DeprecatedCommands.label());
        assert!(harness.query_by_label(&citation).is_none());
        assert!(harness.query_by_label(&deprecated).is_none());
        for unavailable in [Key::C, Key::F] {
            harness.key_press(unavailable);
            harness.run();
        }
        assert!(harness.state().is_empty());
        harness.key_press(Key::R);
        harness.run();
        assert_eq!(harness.state(), &[Choice::Autofix(Rule::ReferenceTies)]);
        harness.get_by_label(&reference).click();
        harness.run();
        harness.key_press(Key::Escape);
        harness.run();
        assert_eq!(
            harness.state(),
            &[
                Choice::Autofix(Rule::ReferenceTies),
                Choice::Autofix(Rule::ReferenceTies),
                Choice::Dismiss
            ],
        );
    }

    #[test]
    fn quick_fix_offers_a_label_at_an_unlabelled_theorem_and_reviews_before_writing() {
        use tex_refactor::Operation;

        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        let source = "\\newtheorem{thm}{Theorem}\n\\begin{document}\nOrdinary prose.\n\\begin{thm}\nA result.\n\\end{thm}\n\\end{document}\n";
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            root.path().join("labels.tex"),
            DocumentKind::Tex,
            None,
        );
        app.settings.autofix.enabled.clear();
        for (text, available) in [("Ordinary prose", false), ("A result", true)] {
            app.store_editor_cursor(
                &context,
                CCursorRange::one(CCursor::new(source.find(text).unwrap())),
            );
            app.open_tex_quick_fix(&context);
            let Some(AppPopup::TexQuickFix { panel, model, .. }) = &app.app_popup else {
                panic!("expected Quick Fix");
            };
            assert!(
                model
                    .admit(Choice::Refactor(Operation::AddLabels))
                    .is_some()
            );
            assert_eq!(
                model.keyboard_choice(
                    &[key(Key::Num5, Modifiers::NONE)],
                    &app.settings.effective_shortcuts(),
                ),
                available.then_some(Choice::Refactor(Operation::AddLabel)),
            );
            let action = model.admit(Choice::Refactor(Operation::AddLabel));
            assert_eq!(action.is_some(), available);
            let panel = *panel;
            app.close_tex_quick_fix(panel, &context, true);
            if let Some(action) = action {
                app.run_tex_quick_fix(panel, action, &context);
                assert!(app.tex_refactor.visible());
                assert_eq!(app.document().source(), source);
            }
        }
    }

    #[test]
    fn quick_fix_math_keys_stay_in_their_page_and_share_the_guarded_conversion() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        let source = "See \\(x\\).\n";
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            root.path().join("math.tex"),
            DocumentKind::Tex,
            None,
        );
        app.settings.auto_save = false;
        app.settings.autofix.enabled.clear();
        app.store_editor_cursor(
            &context,
            CCursorRange::one(CCursor::new(source.find('x').unwrap())),
        );
        app.open_tex_quick_fix(&context);
        let shortcuts = app.settings.effective_shortcuts();
        let Some(AppPopup::TexQuickFix { panel, model, .. }) = &mut app.app_popup else {
            panic!("expected Quick Fix");
        };
        let keyboard_choice = |model: &Model, key_code| {
            model.keyboard_choice(&[key(key_code, Modifiers::NONE)], &shortcuts)
        };
        let display = Choice::Math(r"Display math \[...\]");
        assert!(matches!(model.choose(display), Outcome::Stay));
        assert_eq!(keyboard_choice(model, Key::Num0), Some(Choice::OpenMath));
        assert!(matches!(
            model.choose(Choice::OpenMath),
            Outcome::PageChanged
        ));
        assert_eq!(keyboard_choice(model, Key::Num1), Some(display));
        assert_eq!(keyboard_choice(model, Key::Num0), None);
        assert_eq!(keyboard_choice(model, Key::Escape), Some(Choice::Back));
        assert!(matches!(model.choose(Choice::Back), Outcome::PageChanged));
        assert_eq!(keyboard_choice(model, Key::Escape), Some(Choice::Dismiss));
        assert!(matches!(
            model.choose(Choice::OpenMath),
            Outcome::PageChanged
        ));
        let Outcome::Apply(action) = model.choose(display) else {
            panic!("expected the displayed conversion");
        };
        let panel = *panel;
        app.close_tex_quick_fix(panel, &context, true);
        app.run_tex_quick_fix(panel, action.clone(), &context);
        assert_eq!(app.document().source(), "See \\[x.\\]\n");
        assert_eq!(
            app.status_message(Instant::now()).0,
            "Converted to display math and moved punctuation inside"
        );
        app.run_tex_quick_fix(panel, action, &context);
        assert_eq!(app.document().source(), "See \\[x.\\]\n");
    }

    #[test]
    fn file_menu_label_actions_keep_local_context_actions_and_open_review() {
        let operations: Vec<_> = command_specs(CommandMenu::File)
            .filter_map(|spec| {
                let operation = Operation::for_file_command(spec.command)?;
                assert_eq!(operation.file_command(), Some(spec.command));
                assert_eq!(operation.label(), spec.title);
                Some(operation)
            })
            .collect();
        assert_eq!(
            operations,
            [
                Operation::UnusedLabels,
                Operation::UnnumberUnused,
                Operation::AddLabels
            ]
        );

        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        let source =
            "\\documentclass{article}\n\\begin{document}\n\\section{A section}\n\\end{document}\n";
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            root.path().join("section.tex"),
            DocumentKind::Tex,
            None,
        );
        let cursor = CCursorRange::one(CCursor::new(source.find("A section").unwrap()));
        app.store_editor_cursor(&context, cursor);
        let target = app.tex_refactor_target_at_cursor(&context).unwrap();
        assert!(
            app.tex_refactor_actions(&target)
                .contains(&Operation::AddLabels)
        );
        let menu = tex_refactor::MenuTarget::capture(&app, target).unwrap();
        assert!(menu.actions.contains(&Operation::AddLabel));
        assert!(
            menu.actions
                .iter()
                .all(|operation| operation.file_command().is_none())
        );
        assert!(app.native_command_enabled(AppCommand::AddMissingTexLabels));
        app.execute_app_command(AppCommand::AddMissingTexLabels, &context, None);
        assert!(matches!(
            app.tex_refactor,
            tex_refactor::State::Reviewing(_)
        ));
        assert_eq!(app.document().source(), source);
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
        let old_panel = app.tex_quick_fix_panel().unwrap();
        app.close_tex_quick_fix(old_panel, &context, true);
        route(&mut app, vec![key(chord.logical_key, chord.modifiers)]);
        app.run_tex_quick_fix(old_panel, Action::Autofix(Rule::ReferenceTies), &context);
        assert!(
            !app.autofix.busy(),
            "an old popup cannot submit an action to the reopened popup"
        );
        let Some(AppPopup::TexQuickFix { model, .. }) = &mut app.app_popup else {
            panic!("expected reopened Quick Fix");
        };
        let Availability::Checking(scan) = &mut model.availability else {
            panic!("expected a source scan");
        };
        scan.job.wait_until_ready_for_test().unwrap();
        model.poll();
        assert!(model.applicable(Rule::ReferenceTies));
        assert!(model.applicable(Rule::DisplayMathParagraphs));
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
        app.run_tex_quick_fix(
            old_panel,
            Action::Autofix(Rule::DisplayMathParagraphs),
            &context,
        );
        assert!(!app.autofix.busy());
        app.document_mut()
            .history_step(false, CCursorRange::default())
            .unwrap();
        assert_eq!(app.document().source(), source);
    }
}
