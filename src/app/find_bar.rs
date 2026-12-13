//! Find/Replace presentation state and control events.
//!
//! The bar owns its query controls and the existing revision-keyed search
//! cache. It does not edit documents or decide whether an edit is admitted;
//! those effects remain in the document-window owner.

use super::{METRICS, UiIcon, icon_button, native_hover_text, theme, viewport_scoped_id};
use crate::{document::DocumentKey, search::SearchSession};
use eframe::egui::{self, RichText};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum FocusPhase {
    #[default]
    Inactive,
    Requested,
    Engaged,
    BlurGrace(std::time::Instant),
}

pub(super) struct FindBarState {
    pub(super) edit_events: Vec<egui::Event>,
    pub(super) visible: bool,
    pub(super) replace_visible: bool,
    pub(super) query: String,
    pub(super) replacement: String,
    pub(super) search: SearchSession,
    pub(super) case_sensitive: bool,
    pub(super) regex: bool,
    focus: FocusPhase,
    pub(super) native_height: Option<f32>,
    pub(super) child_focused: bool,
}

impl Default for FindBarState {
    fn default() -> Self {
        Self {
            edit_events: Vec::new(),
            visible: false,
            replace_visible: false,
            query: String::new(),
            replacement: String::new(),
            search: SearchSession::default(),
            case_sensitive: true,
            regex: false,
            focus: FocusPhase::Inactive,
            native_height: None,
            child_focused: false,
        }
    }
}

pub(super) const VIEWPORT_SALT: &str = "find-replace-overlay";

/// Owner-local bounds may cross the editor/preview divider, never the window edge.
pub(super) fn overlay_bounds(owner: egui::Rect, editor: egui::Rect, height: f32) -> egui::Rect {
    let inset = theme::SPACE
        .content
        .min(owner.width().min(owner.height()).max(0.0) * 0.25);
    let available = owner.shrink(inset);
    let width = METRICS
        .editor
        .find_overlay_max_width
        .min(available.width())
        .max(1.0);
    let height = height.min(available.height()).max(1.0);
    let x = (editor.left() + inset).clamp(
        available.left(),
        (available.right() - width).max(available.left()),
    );
    let y = (editor.top() + inset).clamp(
        available.top(),
        (available.bottom() - height).max(available.top()),
    );
    egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(width, height))
}

pub(super) fn query_id(context: &egui::Context) -> egui::Id {
    viewport_scoped_id(context, "find-query")
}

pub(super) fn replacement_id(context: &egui::Context) -> egui::Id {
    viewport_scoped_id(context, "find-replacement")
}

pub(super) fn overlay_layer(context: &egui::Context) -> egui::LayerId {
    egui::LayerId::new(
        egui::Order::Foreground,
        viewport_scoped_id(context, "find-replace-overlay"),
    )
}

pub(super) fn has_focus(context: &egui::Context) -> bool {
    let child = crate::child_view::scoped_child_viewport_id(context, VIEWPORT_SALT);
    if context.input(|input| {
        input
            .raw
            .viewports
            .get(&child)
            .is_some_and(|info| info.focused == Some(true))
    }) {
        return true;
    }
    let focused = context.memory(|memory| memory.focused());
    focused.is_some_and(|id| {
        id == query_id(context)
            || id == replacement_id(context)
            || context
                .read_response(id)
                .is_some_and(|response| response.layer_id == overlay_layer(context))
    })
}

impl FindBarState {
    pub(super) fn request_focus(&mut self) {
        self.focus = FocusPhase::Requested;
    }

    pub(super) fn focus_requested(&self) -> bool {
        matches!(self.focus, FocusPhase::Requested)
    }

    pub(super) fn clear_focus_request(&mut self) {
        if self.focus_requested() {
            self.focus = FocusPhase::Engaged;
        }
    }

    pub(super) fn is_blurring(&self) -> bool {
        matches!(self.focus, FocusPhase::BlurGrace(_))
    }

    #[cfg(test)]
    pub(super) fn fixture_blurred_since(&mut self, since: std::time::Instant) {
        self.focus = FocusPhase::BlurGrace(since);
    }

    pub(super) fn present(&mut self, owner_focused: bool, now: std::time::Instant) -> bool {
        if self.focus_requested() || self.child_focused || owner_focused {
            if !self.focus_requested() {
                self.focus = FocusPhase::Engaged;
            }
            true
        } else {
            let since = match self.focus {
                FocusPhase::BlurGrace(since) => since,
                _ => {
                    self.focus = FocusPhase::BlurGrace(now);
                    now
                }
            };
            now.saturating_duration_since(since) < std::time::Duration::from_millis(150)
        }
    }

    pub(super) fn close(&mut self) {
        self.edit_events.clear();
        self.visible = false;
        self.child_focused = false;
        self.replace_visible = false;
        self.focus = FocusPhase::Inactive;
        // Closing changes presentation only. The revision/query-keyed session
        // keeps the selected match until the document or query actually changes.
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct FindBarActions {
    pub(super) previous: bool,
    pub(super) next: bool,
    pub(super) replace_one: bool,
    pub(super) replace_all: bool,
    pub(super) closed: bool,
}

impl FindBarActions {
    pub(super) fn merge(&mut self, other: Self) {
        self.previous |= other.previous;
        self.next |= other.next;
        self.replace_one |= other.replace_one;
        self.replace_all |= other.replace_all;
        self.closed |= other.closed;
    }
}

/// egui-winit emits Copy/Cut for modified C/X chords too. Recover an
/// explicitly bound Find action before a text field treats it as clipboard input.
pub(super) fn recover_shortcut_events(
    input: &mut egui::InputState,
    bindings: &crate::shortcuts::ShortcutBindings,
) {
    let mut modifiers = input.modifiers;
    for event in &mut input.events {
        if let egui::Event::ModifiersChanged(changed) = event {
            modifiers = *changed;
        }
        let key = match event {
            egui::Event::Copy => egui::Key::C,
            egui::Event::Cut => egui::Key::X,
            _ => continue,
        };
        if matches!(
            bindings.action_for_key_event(key, modifiers),
            Some(
                crate::shortcuts::ShortcutAction::ToggleFindCase
                    | crate::shortcuts::ShortcutAction::ToggleFindRegex
            )
        ) {
            *event = egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            };
        }
    }
}

pub(super) fn show(
    ui: &mut egui::Ui,
    state: &mut FindBarState,
    source: &str,
    document_key: DocumentKey,
    editable: bool,
) -> FindBarActions {
    crate::child_view::deliver_queued_edit_events(ui.ctx(), &mut state.edit_events);
    let match_status = state.match_status(source, document_key);
    show_controls(ui, state, match_status, editable)
}

impl FindBarState {
    pub(super) fn match_status(&mut self, source: &str, document: DocumentKey) -> MatchStatus {
        let results = self.search.results(
            source,
            document,
            &self.query,
            self.case_sensitive,
            self.regex,
        );
        if results.error().is_some() {
            MatchStatus::Invalid
        } else {
            let total = results.len();
            MatchStatus::Count {
                selected: self.search.selected_ordinal().unwrap_or(0),
                total,
            }
        }
    }

    fn copy_controls_from(&mut self, other: &Self) -> bool {
        let search_changed = self.query != other.query
            || self.case_sensitive != other.case_sensitive
            || self.regex != other.regex;
        let changed = search_changed
            || self.replacement != other.replacement
            || self.replace_visible != other.replace_visible;
        if changed {
            self.query.clone_from(&other.query);
            self.replacement.clone_from(&other.replacement);
            self.replace_visible = other.replace_visible;
            self.case_sensitive = other.case_sensitive;
            self.regex = other.regex;
        }
        if search_changed {
            self.search.clear();
        }
        changed
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MatchStatus {
    Invalid,
    Count { selected: usize, total: usize },
}

fn show_controls(
    ui: &mut egui::Ui,
    state: &mut FindBarState,
    match_status: MatchStatus,
    editable: bool,
) -> FindBarActions {
    let mut actions = FindBarActions::default();
    let mut query_changed = false;

    ui.horizontal_wrapped(|ui| {
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.query)
                .id(query_id(ui.ctx()))
                .hint_text("Find")
                .desired_width(METRICS.editor.find_field_width),
        );
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe("find.query", &response);
        if state.focus_requested() {
            response.request_focus();
            state.clear_focus_request();
        }
        if response.changed() {
            state.search.clear();
            query_changed = true;
        }
        if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            if ui.input(|input| input.modifiers.shift) {
                actions.previous = true;
            } else {
                actions.next = true;
            }
            // Single-line TextEdit relinquishes focus on Enter. Return it
            // immediately so repeated Enter/Shift+Enter keeps navigating.
            response.request_focus();
        }
        let label = match match_status {
            MatchStatus::Invalid => "Invalid pattern".to_owned(),
            MatchStatus::Count { selected, total } => format!("{selected}/{total}"),
        };
        ui.label(RichText::new(label).size(theme::TYPE.supporting).weak());
        let case_label = if state.case_sensitive { "Aa" } else { "aa" };
        if native_hover_text(
            ui.selectable_label(state.case_sensitive, case_label),
            if state.case_sensitive {
                "Case-sensitive matching"
            } else {
                "Case-insensitive matching"
            },
        )
        .clicked()
        {
            state.case_sensitive = !state.case_sensitive;
            state.search.clear();
        }
        let regex_button = native_hover_text(
            ui.selectable_label(state.regex, ".*"),
            "Regular expression mode. Supports ., *, +, ?, [], ^, $, \\d, \\w, and \\s.",
        );
        regex_button.context_menu(|ui| {
            ui.label(RichText::new("Regular expressions").strong());
            ui.label(".  any character");
            ui.label("*  zero or more · +  one or more");
            ui.label("?  optional · ^  start · $  end");
            ui.label("[abc] [a-z] [^0-9]  character classes");
            ui.label("\\d digit · \\w word · \\s whitespace");
            ui.label("Replacement text is literal; capture expansion is not supported.");
        });
        if regex_button.clicked() {
            state.regex = !state.regex;
            state.search.clear();
        }
        let replace = ui
            .selectable_label(state.replace_visible, "Replace")
            .on_hover_text("Show or hide replace fields");
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe("find.replace", &replace);
        if replace.clicked() {
            state.replace_visible = !state.replace_visible;
            state.native_height = None;
        }
        actions.previous |= icon_button(ui, UiIcon::Up, "Previous match · Shift+Enter").clicked();
        actions.next |= icon_button(ui, UiIcon::Down, "Next match · Enter").clicked();
        let close = icon_button(ui, UiIcon::Close, "Close · Esc");
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe("find.close", &close);
        if close.clicked() {
            state.close();
            actions.closed = true;
        }
    });

    if state.replace_visible {
        ui.horizontal(|ui| {
            let _replacement = ui.add(
                egui::TextEdit::singleline(&mut state.replacement)
                    .id(replacement_id(ui.ctx()))
                    .hint_text("Replace")
                    .desired_width(METRICS.editor.find_field_width),
            );
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::observe("find.replacement", &_replacement);
            let one = crate::app::icons::action_button_enabled(ui, editable, "Replace");
            let all = crate::app::icons::action_button_enabled(ui, editable, "Replace all");
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            {
                crate::desktop_test::observe("find.replace_one", &one);
                crate::desktop_test::observe("find.replace_all", &all);
            }
            actions.replace_one |= one.clicked();
            actions.replace_all |= all.clicked();
        });
    }

    if query_changed {
        actions.next = true;
    }
    actions
}

#[derive(PartialEq)]
pub(super) struct NativeInput {
    pub(super) document: DocumentKey,
    pub(super) match_status: MatchStatus,
    pub(super) frame: egui::Frame,
    pub(super) width: f32,
    pub(super) owner_height: f32,
    pub(super) present: bool,
    pub(super) editable: bool,
    pub(super) allow_requested_paste: bool,
}

pub(super) struct NativeOutput {
    pub(super) document: DocumentKey,
    pub(super) actions: FindBarActions,
    pub(super) paste_requested: bool,
    pub(super) requested_paste_admitted: bool,
}

/// Owns the independently painted controls until the document viewport applies
/// their actions. The document retains the only source search and edit cache.
#[derive(Default)]
pub(super) struct NativeView {
    input: Option<NativeInput>,
    controls: FindBarState,
    shortcuts: Option<(
        crate::shortcuts::ShortcutOverrides,
        crate::shortcuts::ShortcutBindings,
    )>,
    pending: Option<NativeOutput>,
}

impl NativeView {
    pub(super) fn synchronize(
        &mut self,
        owner: &mut FindBarState,
        input: NativeInput,
        overrides: &crate::shortcuts::ShortcutOverrides,
    ) -> bool {
        let mut changed = if let Some(previous) = &mut self.input {
            // The revision admits actions but does not affect the child layout
            // when the result count and other visible fields are unchanged.
            previous.document = input.document;
            *previous != input
        } else {
            true
        };
        self.input = Some(input);
        changed |= self.controls.copy_controls_from(owner);
        self.controls.visible = owner.visible;
        self.controls.native_height = owner.native_height;
        if owner.focus_requested() && !self.controls.focus_requested() {
            self.controls.request_focus();
            changed = true;
        }
        if !owner.edit_events.is_empty() {
            self.controls.edit_events.append(&mut owner.edit_events);
            changed = true;
        }
        if self
            .shortcuts
            .as_ref()
            .is_none_or(|(saved, _)| saved != overrides)
        {
            let bindings = crate::shortcuts::ShortcutBindings::current(overrides);
            self.shortcuts = Some((overrides.clone(), bindings));
            changed = true;
        }
        changed
    }

    pub(super) fn receive(&mut self, owner: &mut FindBarState) -> Option<NativeOutput> {
        let output = self.pending.take()?;
        owner.copy_controls_from(&self.controls);
        owner.child_focused = self.controls.child_focused;
        owner.native_height = self.controls.native_height;
        if !self.controls.focus_requested() {
            owner.clear_focus_request();
        }
        if output.actions.closed {
            owner.close();
        }
        Some(output)
    }

    pub(super) fn paint(
        &mut self,
        ui: &mut egui::Ui,
        event: crate::child_view::ChildViewInput,
    ) -> bool {
        use super::ShortcutAction;
        let (Some(input), Some((_, shortcuts))) = (&self.input, &self.shortcuts) else {
            return false;
        };
        let controls = &mut self.controls;
        let focused = input.present && event.focused == Some(true);
        let mut changed = controls.child_focused != focused;
        controls.child_focused = focused;
        let mut actions = FindBarActions::default();
        let mut paste_requested = false;
        let mut requested_paste_admitted = false;
        if input.present && controls.visible {
            let before = (
                controls.query.clone(),
                controls.replacement.clone(),
                controls.case_sensitive,
                controls.regex,
                controls.replace_visible,
                controls.focus_requested(),
                controls.native_height,
            );
            let shortcut = ui.ctx().input_mut(|input| {
                recover_shortcut_events(input, shortcuts);
                super::consume_shortcut_action(input, shortcuts, |action| {
                    matches!(
                        action,
                        ShortcutAction::Find
                            | ShortcutAction::FindReplace
                            | ShortcutAction::FindNext
                            | ShortcutAction::FindPrevious
                            | ShortcutAction::ReplaceOne
                            | ShortcutAction::ReplaceAll
                            | ShortcutAction::ToggleFindCase
                            | ShortcutAction::ToggleFindRegex
                            | ShortcutAction::CloseTab
                            | ShortcutAction::CloseWindow
                    )
                })
            });
            let close_shortcut = match shortcut {
                Some(ShortcutAction::ToggleFindCase) => {
                    controls.case_sensitive = !controls.case_sensitive;
                    false
                }
                Some(ShortcutAction::ToggleFindRegex) => {
                    controls.regex = !controls.regex;
                    false
                }
                Some(ShortcutAction::FindNext | ShortcutAction::FindPrevious) => {
                    actions.next = shortcut == Some(ShortcutAction::FindNext);
                    actions.previous = shortcut == Some(ShortcutAction::FindPrevious);
                    false
                }
                Some(ShortcutAction::ReplaceOne | ShortcutAction::ReplaceAll) => {
                    if controls.replace_visible {
                        actions.replace_one = shortcut == Some(ShortcutAction::ReplaceOne);
                        actions.replace_all = shortcut == Some(ShortcutAction::ReplaceAll);
                    } else {
                        controls.replace_visible = true;
                        controls.native_height = None;
                    }
                    false
                }
                Some(ShortcutAction::FindReplace) if !controls.replace_visible => {
                    controls.replace_visible = true;
                    controls.native_height = None;
                    false
                }
                Some(_) => true,
                None => false,
            };
            if event.cancel_pressed || event.close_requested || close_shortcut {
                controls.close();
                actions.closed = true;
            } else {
                let physical = super::prepare_child_widget_edit_events(
                    ui.ctx(),
                    shortcuts,
                    input.allow_requested_paste,
                );
                paste_requested = physical.paste_requested;
                requested_paste_admitted = physical.requested_paste_admitted;
                crate::child_view::deliver_queued_edit_events(ui.ctx(), &mut controls.edit_events);
                let response = input.frame.show(ui, |ui| {
                    ui.set_width((input.width - input.frame.total_margin().sum().x).max(1.0));
                    ui.set_max_height(input.owner_height);
                    actions.merge(show_controls(
                        ui,
                        controls,
                        input.match_status,
                        input.editable,
                    ));
                });
                let height = response
                    .response
                    .rect
                    .height()
                    .ceil()
                    .min(input.owner_height - 2.0 * theme::SPACE.content)
                    .max(1.0);
                controls.native_height = Some(height);
            }
            changed |= before.0 != controls.query
                || before.1 != controls.replacement
                || before.2 != controls.case_sensitive
                || before.3 != controls.regex
                || before.4 != controls.replace_visible
                || before.5 != controls.focus_requested()
                || before.6 != controls.native_height;
        }
        changed |=
            actions != FindBarActions::default() || paste_requested || requested_paste_admitted;
        if changed {
            let output = self.pending.get_or_insert(NativeOutput {
                document: input.document,
                actions: FindBarActions::default(),
                paste_requested: false,
                requested_paste_admitted: false,
            });
            output.actions.merge(actions);
            output.paste_requested |= paste_requested;
            output.requested_paste_admitted |= requested_paste_admitted;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_find_only_redraws_when_controls_or_the_visible_match_count_change() {
        let mut native = NativeView::default();
        let mut owner = FindBarState {
            visible: true,
            ..Default::default()
        };
        let overrides = crate::shortcuts::ShortcutOverrides::default();
        let input = |revision, total| NativeInput {
            document: DocumentKey::new(
                tiptoptyp_core::document::WindowSessionId::new(1),
                0,
                revision,
            ),
            match_status: MatchStatus::Count { selected: 0, total },
            frame: egui::Frame::NONE,
            width: 520.0,
            owner_height: 500.0,
            present: true,
            editable: true,
            allow_requested_paste: false,
        };
        assert!(native.synchronize(&mut owner, input(1, 0), &overrides));
        assert!(!native.synchronize(&mut owner, input(2, 0), &overrides));
        assert_eq!(
            native.input.as_ref().unwrap().document,
            input(2, 0).document
        );
        assert!(native.synchronize(&mut owner, input(3, 1), &overrides));
        owner.request_focus();
        assert!(native.synchronize(&mut owner, input(3, 1), &overrides));
    }

    #[test]
    fn enter_navigates_actual_find_field_only_and_retains_focus() {
        use egui_kittest::{Harness, kittest::Queryable as _};
        let mut harness = Harness::builder()
            .with_size(egui::vec2(620.0, 160.0))
            .build_ui_state(
                |ui, (state, emitted): &mut (FindBarState, Vec<FindBarActions>)| {
                    let actions = show(
                        ui,
                        state,
                        "alpha beta alpha",
                        DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(1), 0, 0),
                        true,
                    );
                    if actions != FindBarActions::default() {
                        emitted.push(actions);
                    }
                    let _ = ui.button("Other control");
                },
                (
                    FindBarState {
                        visible: true,
                        query: "alpha".into(),
                        focus: FocusPhase::Requested,
                        ..Default::default()
                    },
                    Vec::new(),
                ),
            );
        harness.run();
        assert!(harness.state().1.is_empty());
        for shift in [false, true, false] {
            harness.key_press_modifiers(
                if shift {
                    egui::Modifiers::SHIFT
                } else {
                    egui::Modifiers::NONE
                },
                egui::Key::Enter,
            );
            harness.run();
            let actions = harness
                .state_mut()
                .1
                .pop()
                .expect("Find emitted navigation");
            assert_eq!(actions.previous, shift);
            assert_eq!(actions.next, !shift);
            assert!(!actions.closed && !actions.replace_one && !actions.replace_all);
            assert!(harness.state().1.is_empty(), "one action per key press");
            assert!(
                harness
                    .ctx
                    .memory(|memory| memory.has_focus(query_id(&harness.ctx)))
            );
            assert_eq!(harness.state().0.query, "alpha");
        }
        harness.get_by_label("Other control").click();
        harness.run();
        for modifiers in [egui::Modifiers::NONE, egui::Modifiers::SHIFT] {
            harness.key_press_modifiers(modifiers, egui::Key::Enter);
            harness.run();
            assert!(
                harness.state().1.is_empty(),
                "unfocused Find must ignore Enter"
            );
        }
    }

    #[test]
    fn replace_all_has_its_own_accessible_action_and_respects_read_only() {
        use egui_kittest::{
            Harness,
            kittest::{NodeT as _, Queryable as _},
        };
        for editable in [true, false] {
            let state = FindBarState {
                replace_visible: true,
                query: "alpha".into(),
                ..Default::default()
            };
            let mut harness = Harness::builder()
                .with_size(egui::vec2(620.0, 160.0))
                .build_ui_state(
                    move |ui, (state, replaced): &mut (FindBarState, bool)| {
                        let actions = show(
                            ui,
                            state,
                            "alpha alpha",
                            DocumentKey::new(
                                tiptoptyp_core::document::WindowSessionId::new(1),
                                0,
                                0,
                            ),
                            editable,
                        );
                        *replaced |= actions.replace_all;
                        assert!(!actions.replace_one);
                    },
                    (state, false),
                );
            harness.run();
            let button =
                harness.get_by_role_and_label(egui::accesskit::Role::Button, "Replace all");
            if editable {
                button.click();
                harness.run();
                assert!(harness.state().1);
            } else {
                assert!(button.accesskit_node().is_disabled());
                assert!(!harness.state().1);
            }
        }
    }

    #[test]
    fn replace_toggle_and_close_need_only_one_click() {
        use egui_kittest::{Harness, kittest::Queryable as _};
        let mut harness = Harness::builder()
            .with_size(egui::vec2(460.0, 160.0))
            .build_ui_state(
                |ui, state: &mut FindBarState| {
                    show(
                        ui,
                        state,
                        "alpha",
                        DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(1), 0, 0),
                        true,
                    );
                },
                FindBarState {
                    visible: true,
                    ..Default::default()
                },
            );
        harness.run();
        for expected in [true, false, true, false] {
            harness
                .get_all_by_role_and_label(egui::accesskit::Role::Button, "Replace")
                .next()
                .unwrap()
                .click();
            harness.run();
            assert_eq!(harness.state().replace_visible, expected);
        }
        harness
            .get_by_role_and_label(egui::accesskit::Role::Button, "Close · Esc")
            .click();
        harness.run();
        assert!(!harness.state().visible);
    }

    #[test]
    fn native_focus_handoff_is_not_a_close_and_external_blur_hides_after_grace() {
        let mut state = FindBarState {
            visible: true,
            ..Default::default()
        };
        let now = std::time::Instant::now();
        assert!(state.present(false, now));
        state.child_focused = true;
        assert!(state.present(false, now + std::time::Duration::from_secs(1)));
        state.child_focused = false;
        assert!(state.present(false, now + std::time::Duration::from_secs(2)));
        assert!(!state.present(false, now + std::time::Duration::from_secs(3)));
        assert!(state.visible);
        assert!(state.present(true, now + std::time::Duration::from_secs(4)));
    }

    #[test]
    fn a_requested_focus_survives_native_handoff_and_close_clears_the_grace() {
        let mut state = FindBarState {
            visible: true,
            ..Default::default()
        };
        let now = std::time::Instant::now();
        state.request_focus();
        assert!(state.present(false, now));
        assert!(state.focus_requested());
        assert!(!state.is_blurring());
        state.clear_focus_request();
        assert!(state.present(false, now));
        assert!(state.is_blurring());
        assert!(!state.present(false, now + std::time::Duration::from_millis(150)));
        state.request_focus();
        assert!(state.present(false, now + std::time::Duration::from_secs(1)));
        state.close();
        assert!(!state.focus_requested());
        assert!(!state.is_blurring());
        state.visible = true;
        assert!(state.present(false, now + std::time::Duration::from_secs(2)));
    }

    #[test]
    fn overlay_crosses_the_editor_divider_but_stays_inside_its_owner() {
        let owner = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 600.0));
        let editor = egui::Rect::from_min_max(egui::pos2(200.0, 60.0), egui::pos2(480.0, 550.0));
        let bounds = overlay_bounds(owner, editor, 100.0);
        assert!(bounds.right() > editor.right());
        assert!(owner.contains_rect(bounds));
        assert_eq!(bounds.width(), METRICS.editor.find_overlay_max_width);
        for size in [egui::vec2(320.0, 200.0), egui::vec2(1.0, 1.0)] {
            let owner = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let bounds = overlay_bounds(owner, owner, 500.0);
            assert!(bounds.is_finite() && bounds.is_positive());
            if size.x > 1.0 {
                assert!(owner.contains_rect(bounds));
            }
        }
    }

    #[test]
    fn default_bar_is_closed_and_keeps_search_state_local() {
        let state = FindBarState::default();
        assert!(!state.visible);
        assert!(state.query.is_empty());
        assert!(state.replacement.is_empty());
        assert!(state.case_sensitive);
        assert!(!state.regex);
    }

    #[test]
    fn actions_are_plain_control_intents() {
        let actions = FindBarActions {
            next: true,
            replace_all: true,
            ..Default::default()
        };
        assert!(actions.next && actions.replace_all);
        assert!(!actions.closed);
    }

    #[test]
    fn bar_renders_from_local_state_without_an_app_owner() {
        use egui_kittest::Harness;
        let source = "alpha beta";
        let mut harness = Harness::builder().build_ui_state(
            |ui, state: &mut FindBarState| {
                let actions = show(
                    ui,
                    state,
                    source,
                    DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(1), 0, 0),
                    true,
                );
                assert!(!actions.next);
                assert_eq!(
                    state
                        .search
                        .results(
                            source,
                            DocumentKey::new(
                                tiptoptyp_core::document::WindowSessionId::new(1),
                                0,
                                0
                            ),
                            "",
                            true,
                            false
                        )
                        .len(),
                    0
                );
            },
            FindBarState::default(),
        );
        harness.run();
    }
}
