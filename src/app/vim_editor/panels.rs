//! Workbench focus routing for Vim window commands.
use super::*;
use crate::explorer::ExplorerSection;
use vim::{Pane, PanelKey};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Panel {
    Explorer(ExplorerSection),
    Source,
    Preview(preview_controls::Target),
    Bottom(PanelTab),
}

const BOTTOM_TABS: [PanelTab; 3] = [PanelTab::Problems, PanelTab::Terminal, PanelTab::Activity];

pub(super) struct PanelPrefix {
    owner: Panel,
    widget: Option<egui::Id>,
    keys: Vec<Key>,
    started: Instant,
}

impl EditorApp {
    pub(in crate::app) fn handle_vim_panel_shortcuts(
        &mut self,
        context: &egui::Context,
        viewport: egui::ViewportId,
    ) -> bool {
        let prefix = self.vim_editor.panel_prefix.take();
        if !self.settings.vim_mode
            || !context.input_for(viewport, |input| input.focused)
            || self.app_popup.is_some()
            || self.document_diff.is_some()
            || self.document_flow_busy()
            || self.process_close_pending()
            || self.vim_editor.prompt.is_some()
        {
            return false;
        }

        let widget = context.memory(|memory| memory.focused());
        if viewport == context.viewport_id() && widget == Some(source_editor_id(context)) {
            // Source commands share the editor's mode and mapping state.
            return false;
        }
        if prefix.is_none()
            && !context.input_for(viewport, |input| input.events.iter().any(is_panel_prefix))
        {
            return false;
        }

        let Some(owner) = self.vim_focused_panel(context, viewport) else {
            return false;
        };
        let terminal_grid = owner == Panel::Bottom(PanelTab::Terminal)
            && widget == Some(terminal_id(context))
            && !self.terminal.is_off();
        let now = Instant::now();
        let mut prefix = prefix.filter(|prefix| {
            prefix.owner == owner
                && prefix.widget == widget
                && now.duration_since(prefix.started) < Duration::from_secs(3)
        });
        let direction = context.input_mut_for(viewport, |input| {
            let mut pending_move = None;
            let mut events = std::mem::take(&mut input.events).into_iter().peekable();
            while let Some(event) = events.next() {
                // A held prefix is a single command. Don't send the Kitty
                // release for a Control+W press that the app intercepted.
                if matches!(
                    event,
                    egui::Event::Key { key: egui::Key::W, modifiers, pressed, repeat, .. }
                        if modifiers.ctrl && !modifiers.shift && !modifiers.mac_cmd
                            && !modifiers.alt && (!pressed || repeat)
                ) {
                    continue;
                }
                let mut text = None;
                let key = if let egui::Event::Key {
                    key: physical,
                    pressed: true,
                    modifiers,
                    ..
                } = &event
                    && !modifiers.ctrl
                    && !modifiers.mac_cmd
                    && !modifiers.alt
                    && expects_text(*physical)
                    && let Some(egui::Event::Text(value)) = events.peek()
                {
                    let key = panel_text_key(value);
                    text = events.next();
                    key
                } else {
                    match &event {
                        egui::Event::Text(value) => panel_text_key(value),
                        _ => event_key(&event),
                    }
                };
                if matches!(event, egui::Event::PointerButton { pressed: true, .. }) {
                    prefix = None;
                }

                let consumed = if pending_move.is_some() {
                    false
                } else if let Some(key) = key {
                    let starting = is_panel_prefix(&event);
                    if let Some(mut chord) = prefix.take().or_else(|| {
                        starting.then(|| PanelPrefix {
                            owner,
                            widget,
                            keys: Vec::new(),
                            started: now,
                        })
                    }) {
                        chord.keys.push(key);
                        if terminal_grid && chord.keys == [Key::Ctrl('w'), Key::Char('.')] {
                            // Vim's literal-prefix chord. Let Ghostty encode the normal
                            // keyboard event, including its Kitty keyboard protocol.
                            let ctrl = Modifiers {
                                ctrl: true,
                                command: !cfg!(target_os = "macos"),
                                ..Modifiers::NONE
                            };
                            for pressed in [true, false] {
                                input.events.push(egui::Event::Key {
                                    key: egui::Key::W,
                                    physical_key: Some(egui::Key::W),
                                    pressed,
                                    repeat: false,
                                    modifiers: ctrl,
                                });
                            }
                            true
                        } else {
                            match vim::panel_key(&chord.keys, &self.settings.vim_key_bindings) {
                                PanelKey::Pending => {
                                    prefix = Some(chord);
                                    true
                                }
                                PanelKey::Move(direction) => {
                                    pending_move = Some(direction);
                                    true
                                }
                                PanelKey::Ignore => true,
                                PanelKey::Pass => key == Key::Escape,
                            }
                        }
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !consumed {
                    input.events.push(event);
                    input.events.extend(text);
                }
            }
            pending_move
        });
        self.vim_editor.panel_prefix = prefix;
        let moved =
            direction.is_some_and(|direction| self.move_vim_panel(context, owner, direction));
        if moved {
            // The pending batch belonged to the old focus. In particular,
            // ordinary text must not reach the source outside Vim dispatch.
            context.input_mut_for(viewport, |input| {
                input.events.retain(|event| !typing_event(event));
            });
        }
        moved
    }

    fn vim_focused_panel(
        &self,
        context: &egui::Context,
        viewport: egui::ViewportId,
    ) -> Option<Panel> {
        if viewport == context.viewport_id() {
            if self.terminal_focused(context, viewport) {
                return Some(Panel::Bottom(PanelTab::Terminal));
            }
            if self.problems_focused(context, viewport) {
                return Some(Panel::Bottom(PanelTab::Problems));
            }
            if self.activity_focused(context, viewport) {
                return Some(Panel::Bottom(PanelTab::Activity));
            }
            if !self.bottom_panel.is_maximized()
                && self.explorer.panel_visible()
                && let Some(section) = explorer_view::focused_rendered_section(context)
            {
                return Some(Panel::Explorer(section));
            }
        }
        self.focused_vim_preview(context)
            .or_else(|| self.focused_preview_target(context))
            .map(Panel::Preview)
    }

    pub(super) fn move_vim_panel(
        &mut self,
        context: &egui::Context,
        from: Panel,
        direction: Pane,
    ) -> bool {
        // egui can queue spatial navigation from the raw arrow key before
        // the Vim router consumes the chord.
        context.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
        if direction == Pane::Up
            && matches!(from, Panel::Bottom(_))
            && self.bottom_panel.is_maximized()
        {
            self.bottom_panel.toggle_maximized();
        }
        let maximized = self.bottom_panel.is_maximized();
        let sections = self.settings.explorer_order.sections();
        let sections: Vec<_> = sections
            .into_iter()
            .filter(|section| *section != ExplorerSection::Git || self.git.visible)
            .collect();
        let explorer = (!maximized).then(|| {
            let section = self
                .explorer
                .maximized_section(self.git.visible)
                .or_else(|| sections.first().copied())
                .unwrap_or(ExplorerSection::Files);
            Panel::Explorer(section)
        });
        let source = (!maximized
            && !self.tabs.is_empty()
            && self.document().kind().is_editable()
            && self.view_mode.shows_code())
        .then_some(Panel::Source);
        let asset = self.vim_asset_preview_target().map(Panel::Preview);
        let preview = self
            .main_preview_controls_target()
            .filter(|target| *target == preview_controls::Target::Source)
            .map(Panel::Preview);
        let main = [source.or(asset), preview];
        let first = main[0].or(main[1]);
        let bottom = self.bottom_panel.selected().map(Panel::Bottom);
        let to = match (from, direction) {
            (_, Pane::Next | Pane::Previous) => {
                let visible: Vec<_> = [
                    explorer.filter(|_| self.explorer.panel_visible()),
                    main[0],
                    main[1],
                    bottom,
                ]
                .into_iter()
                .flatten()
                .collect();
                cycle_from(&visible, from, direction == Pane::Previous)
            }
            (Panel::Explorer(section), Pane::Up | Pane::Down) => {
                adjacent(&sections, section, direction == Pane::Up)
                    .map(Panel::Explorer)
                    .or_else(|| bottom.filter(|_| direction == Pane::Down))
            }
            (Panel::Explorer(_), Pane::Right) => first,
            (Panel::Source | Panel::Preview(_), Pane::Left) if main[1] == Some(from) => {
                main[0].or(explorer)
            }
            (Panel::Source | Panel::Preview(_), Pane::Left) => explorer,
            (Panel::Source | Panel::Preview(_), Pane::Right) if main[0] == Some(from) => main[1],
            (Panel::Source | Panel::Preview(_), Pane::Down) => {
                bottom.or(Some(Panel::Bottom(PanelTab::Problems)))
            }
            (Panel::Bottom(_), Pane::Up) => first.or(explorer),
            (Panel::Bottom(tab), Pane::Left | Pane::Right) => {
                adjacent(&BOTTOM_TABS, tab, direction == Pane::Left).map(Panel::Bottom)
            }
            _ => None,
        };
        let Some(to) = to.filter(|to| *to != from) else {
            if direction == Pane::Up && matches!(from, Panel::Bottom(_)) {
                context.request_repaint();
            }
            return false;
        };

        let name = match to {
            Panel::Explorer(section) => {
                self.explorer.focus_section(section);
                section.title()
            }
            Panel::Source => {
                self.focus_source_editor(context);
                "Source editor"
            }
            Panel::Preview(target) => {
                if !self.focus_vim_preview(context, target) {
                    return false;
                }
                "Preview"
            }
            Panel::Bottom(tab) => {
                self.reveal_bottom_panel_tab(tab, context);
                match tab {
                    PanelTab::Problems => "Problems",
                    PanelTab::Terminal => "Terminal",
                    PanelTab::Activity => "Activity",
                }
            }
        };
        self.vim_editor.state.cancel_pending();
        self.report_action(NoticeKind::Info, format!("Focused {name}"));
        context.request_repaint();
        true
    }
}

fn is_panel_prefix(event: &egui::Event) -> bool {
    matches!(event, egui::Event::Key { repeat: false, .. })
        && event_key(event) == Some(Key::Ctrl('w'))
}

fn expects_text(key: egui::Key) -> bool {
    key.symbol_or_name().len() == 1
        || matches!(
            key,
            egui::Key::Space | egui::Key::Quote | egui::Key::Minus | egui::Key::IntlBackslash
        )
}

fn panel_text_key(text: &str) -> Option<Key> {
    let mut characters = text.chars();
    let character = characters.next()?;
    characters.next().is_none().then_some(Key::Char(character))
}

fn adjacent<T: Copy + Eq>(items: &[T], item: T, backward: bool) -> Option<T> {
    let index = items.iter().position(|candidate| *candidate == item)?;
    let next = if backward {
        index.checked_sub(1)?
    } else {
        index + 1
    };
    items.get(next).copied()
}

fn cycle_from(visible: &[Panel], from: Panel, backward: bool) -> Option<Panel> {
    if visible.len() < 2 {
        return None;
    }
    let belongs_to_current = |candidate: &Panel| {
        *candidate == from || matches!((candidate, from), (Panel::Explorer(_), Panel::Explorer(_)))
    };
    let Some(index) = visible.iter().position(belongs_to_current) else {
        return if backward {
            visible.last()
        } else {
            visible.first()
        }
        .copied();
    };
    let next = if backward {
        (index + visible.len() - 1) % visible.len()
    } else {
        (index + 1) % visible.len()
    };
    visible.get(next).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vim_panel_printable_keys_pair_with_text_but_arrows_stand_alone() {
        assert!(expects_text(egui::Key::Period));
        assert!(expects_text(egui::Key::Quote));
        assert!(expects_text(egui::Key::Minus));
        assert!(!expects_text(egui::Key::ArrowDown));
        assert!(!expects_text(egui::Key::Enter));
    }

    #[test]
    fn vim_cycle_wraps_and_keeps_explorer_together() {
        let files = Panel::Explorer(ExplorerSection::Files);
        let labels = Panel::Explorer(ExplorerSection::Tags);
        let problems = Panel::Bottom(PanelTab::Problems);
        let panes = [files, Panel::Source, problems];
        assert_eq!(cycle_from(&panes, labels, false), Some(Panel::Source));
        assert_eq!(cycle_from(&panes, labels, true), Some(problems));
        assert_eq!(cycle_from(&panes, problems, false), Some(files));
        assert_eq!(cycle_from(&[files], labels, false), None);
        assert_eq!(
            adjacent(&BOTTOM_TABS, PanelTab::Terminal, false),
            Some(PanelTab::Activity)
        );
    }

    #[test]
    fn vim_panel_commands_share_normal_mappings_and_leave_unrelated_keys_alone() {
        let bindings = vim::VimBindings::from([
            ("normal:<C-w>a".into(), "<C-w><Up>".into()),
            ("normal:<C-w>H".into(), "".into()),
        ]);
        let prefix = Key::Ctrl('w');
        assert_eq!(vim::panel_key(&[prefix], &bindings), PanelKey::Pending);
        assert_eq!(
            vim::panel_key(&[prefix, Key::Char('a')], &bindings),
            PanelKey::Move(Pane::Up)
        );
        assert_eq!(
            vim::panel_key(&[prefix, Key::Char('H')], &bindings),
            PanelKey::Ignore
        );
        assert_eq!(
            vim::panel_key(&[prefix, Key::Char('W')], &bindings),
            PanelKey::Move(Pane::Previous)
        );
        assert_eq!(
            vim::panel_key(&[prefix, Key::Char('x')], &bindings),
            PanelKey::Pass
        );
    }
}
