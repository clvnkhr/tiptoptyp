//! Native tool windows paint against their document on the UI thread.
//! Window-local input can update the presentation without laying out the
//! document. Effects that address the parent wait for that viewport's pass.

use super::{ChildViewHost, ChildViewSpec, DocumentKey, EditorApp, egui};
use crate::{
    child_view::ChildViewInput,
    window_host::{self, Token},
    windowing::DocumentToken,
};
use std::sync::Arc;

type Apply = Box<dyn FnOnce(&mut EditorApp, &egui::Context)>;

struct ChildAction {
    parent: egui::ViewportId,
    host: Option<Token>,
    document: DocumentKey,
    apply: Apply,
}

#[derive(Default)]
pub(super) struct OwnedChildren {
    document: Option<DocumentToken>,
    pending: Vec<ChildAction>,
}

impl EditorApp {
    pub(crate) fn bind_document_host(&mut self, token: DocumentToken) {
        self.owned_children.document = Some(token);
    }

    pub(super) fn show_owned_child(
        &mut self,
        context: &egui::Context,
        spec: ChildViewSpec,
        appearance: egui::Theme,
        style: &Arc<egui::Style>,
        body: impl Fn(&mut Self, &mut egui::Ui, ChildViewInput) + Send + Sync + 'static,
    ) {
        let captures = self.captures.clone();
        if !context.embed_viewports()
            && let Some(document) = self.owned_children.document
        {
            ChildViewHost::show_deferred(
                context,
                &captures,
                spec,
                appearance,
                style,
                move |ui, input| {
                    document.with_editor(|editor| {
                        editor.apply_child_actions(ui.ctx());
                        body(editor, ui, input);
                    });
                },
            );
            return;
        }

        // Embedded renderers have no separate OS surfaces. Bare EditorApp
        // test fixtures also use the immediate adapter to drive semantic input.
        assert!(
            context.embed_viewports() || cfg!(test),
            "native child needs a document host"
        );
        ChildViewHost::show_embedded_or_test(
            context,
            &captures,
            spec,
            appearance,
            style,
            |ui, input| {
                body(self, ui, input);
            },
        );
        self.apply_child_actions(context);
    }

    pub(super) fn after_child_paint(
        &mut self,
        context: &egui::Context,
        apply: impl FnOnce(&mut Self, &egui::Context) + 'static,
    ) {
        let id = context.viewport_id();
        let parent = if context.embed_viewports() {
            id
        } else {
            context.parent_viewport_id()
        };
        let host = (id != parent)
            .then(|| window_host::current(context, id))
            .flatten();
        self.owned_children.pending.push(ChildAction {
            parent,
            host,
            document: self.document().key(),
            apply: Box::new(apply),
        });
        context.request_repaint_of(parent);
    }

    pub(super) fn apply_child_actions(&mut self, context: &egui::Context) {
        if self.owned_children.pending.is_empty() {
            return;
        }
        for action in std::mem::take(&mut self.owned_children.pending) {
            if action
                .host
                .is_some_and(|host| window_host::current(context, host.id) != Some(host))
            {
                continue;
            }
            if action.parent != context.viewport_id() {
                self.owned_children.pending.push(action);
            } else if action.document == self.document().key() {
                (action.apply)(self, context);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{child_view::scoped_child_viewport_id, windowing::DocumentHost};
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn tool_input_stays_in_its_viewport_and_effects_apply_once_to_its_owner() {
        let context = egui::Context::default();
        context.set_embed_viewports(false);
        let directory = tempfile::tempdir().unwrap();
        let owner = DocumentHost::new(EditorApp::dormant_for_tests(
            &context,
            directory.path().into(),
        ));
        let salt = "owned-child-fixture";
        let viewport = scoped_child_viewport_id(&context, salt);
        let paints = Arc::new(AtomicUsize::new(0));
        let effects = Arc::new(AtomicUsize::new(0));
        let mut input = egui::RawInput::default();
        input.viewports.insert(
            viewport,
            egui::ViewportInfo {
                parent: Some(egui::ViewportId::ROOT),
                ..Default::default()
            },
        );
        let output = context.run_ui(input.clone(), |ui| {
            let theme = ui.ctx().theme();
            let style = ui.ctx().style_of(theme);
            let paints = paints.clone();
            let effects = effects.clone();
            owner.borrow_mut().show_owned_child(
                ui.ctx(),
                ChildViewSpec::persistent(
                    salt,
                    "Fixture",
                    [300.0, 240.0],
                    [200.0, 160.0],
                    "fixture",
                ),
                theme,
                &style,
                move |app, ui, _| {
                    paints.fetch_add(1, Ordering::Relaxed);
                    if ui.input_mut(|input| {
                        input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                    }) {
                        let effects = effects.clone();
                        app.after_child_paint(ui.ctx(), move |_, context| {
                            assert_eq!(context.viewport_id(), egui::ViewportId::ROOT);
                            effects.fetch_add(1, Ordering::Relaxed);
                        });
                    }
                },
            );
        });
        assert_eq!(paints.load(Ordering::Relaxed), 0);
        assert!(output.viewport_output[&viewport].class == egui::ViewportClass::Deferred);
        let callback = output.viewport_output[&viewport]
            .viewport_ui_cb
            .clone()
            .unwrap();
        output.drop_without_applying_deltas();
        let root_frame = context.cumulative_frame_nr_for(egui::ViewportId::ROOT);
        let mut child = input.clone();
        child.viewport_id = viewport;
        for _ in 0..3 {
            child.events = vec![egui::Event::PointerMoved(egui::pos2(30.0, 40.0))];
            context
                .run_ui(child.clone(), |ui| callback(ui))
                .drop_without_applying_deltas();
        }
        assert!(paints.load(Ordering::Relaxed) >= 3);
        assert_eq!(
            context.cumulative_frame_nr_for(egui::ViewportId::ROOT),
            root_frame
        );
        let enter = |pressed| egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        child.events = vec![enter(true)];
        let dispatch = || {
            context
                .run_ui(input.clone(), |ui| {
                    owner.borrow_mut().apply_child_actions(ui.ctx())
                })
                .drop_without_applying_deltas();
        };
        context
            .run_ui(child.clone(), |ui| callback(ui))
            .drop_without_applying_deltas();
        assert_eq!(effects.load(Ordering::Relaxed), 0);
        dispatch();
        dispatch();
        assert_eq!(effects.load(Ordering::Relaxed), 1);
        child.events = vec![enter(false), enter(true)];
        context
            .run_ui(child, |ui| callback(ui))
            .drop_without_applying_deltas();
        assert_eq!(owner.borrow_mut().owned_children.pending.len(), 1);
        ChildViewHost::close(&context, salt);
        dispatch();
        assert_eq!(effects.load(Ordering::Relaxed), 1);
    }
}
