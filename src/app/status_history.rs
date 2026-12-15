//! Selection and focus belong to one open status history popup.
use super::{
    NoticeKind, STATUS_LOG_ROW_HEIGHT, STATUS_LOG_TIMESTAMP_WIDTH, StatusLogEntry, UiIcon,
    notice_color, static_icon,
};
use crate::{
    shortcuts::{ShortcutAction, ShortcutBindings, consume_dialog_action},
    theme,
};
use eframe::egui::{self, Align, Key, Modifiers, RichText, Sense};
use std::collections::VecDeque;

const SIDE_BY_SIDE_MIN: f32 = 560.0;

/// Record shortcuts and gestures, never typed text, clipboard contents or coordinates.
pub(super) fn gesture(context: &egui::Context) -> Option<String> {
    let event = context.input(|input| {
        input
            .raw
            .events
            .iter()
            .rev()
            .find_map(|event| match *event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.command
                    || modifiers.ctrl
                    || modifiers.alt
                    || matches!(
                        key,
                        Key::Enter
                            | Key::Escape
                            | Key::Tab
                            | Key::Backspace
                            | Key::Delete
                            | Key::ArrowUp
                            | Key::ArrowDown
                            | Key::ArrowLeft
                            | Key::ArrowRight
                    ) =>
                {
                    Some(Ok(egui::KeyboardShortcut::new(modifiers, key)))
                }
                egui::Event::PointerButton {
                    button,
                    pressed: false,
                    ..
                } => Some(Err(match button {
                    egui::PointerButton::Secondary => "Right-click",
                    egui::PointerButton::Middle => "Middle-click",
                    _ if input.pointer.button_double_clicked(button) => "Double-click",
                    _ => "Click",
                })),
                egui::Event::Paste(_) => Some(Err("Paste")),
                egui::Event::Cut => Some(Err("Cut")),
                egui::Event::Copy => Some(Err("Copy")),
                _ => None,
            })
    })?;
    Some(event.map_or_else(str::to_owned, |shortcut| context.format_shortcut(&shortcut)))
}

pub(super) struct History {
    // A snapshot keeps the selected entry stable while background jobs add new statuses.
    entries: VecDeque<StatusLogEntry>,
    selected: usize,
    initial_focus_pending: bool,
    detail_scroll: f32,
    popup_focus: super::PopupFocus,
    dismiss: Option<bool>,
}

impl History {
    pub(super) fn new(entries: &VecDeque<StatusLogEntry>) -> Self {
        Self {
            entries: entries.clone(),
            selected: 0,
            initial_focus_pending: true,
            detail_scroll: 0.0,
            popup_focus: super::PopupFocus::default(),
            dismiss: None,
        }
    }

    pub(super) fn dismissal(&self) -> Option<bool> {
        self.dismiss
    }

    pub(super) fn observe_focus(
        &mut self,
        ctx: &egui::Context,
        input: crate::child_view::ChildViewInput,
    ) {
        let now = std::time::Instant::now();
        let explicit = input.cancel_pressed || input.close_requested;
        if explicit || self.popup_focus.observe(input.focused, now) {
            self.dismiss = Some(explicit);
        } else if let Some(started) = self.popup_focus.blur_started() {
            let elapsed = now.saturating_duration_since(started);
            if elapsed < super::POPUP_BLUR_GRACE {
                ctx.request_repaint_after(super::POPUP_BLUR_GRACE - elapsed);
            }
        }
    }

    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn inspection(&self) -> serde_json::Value {
        serde_json::json!({
            "visible": true,
            "index": (!self.entries.is_empty()).then_some(self.selected),
            "selected": self.entries.get(self.selected).map(|entry| &entry.detail),
        })
    }

    pub(super) fn copy_selected(&self, context: &egui::Context) {
        if let Some(entry) = self.entries.get(self.selected) {
            context.copy_text(entry.detail.clone());
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, focused: bool, shortcuts: &ShortcutBindings) {
        let copy_shortcut = shortcuts.egui(ShortcutAction::Copy);
        let mut copy = ui
            .horizontal(|ui| {
                ui.label(RichText::new("Recent status").strong());
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    let button =
                        ui.add_enabled(!self.entries.is_empty(), egui::Button::new("Copy"));
                    if let Some(chord) = copy_shortcut {
                        button
                            .on_hover_text(format!(
                                "Copy selected status ({})",
                                ui.ctx().format_shortcut(&chord)
                            ))
                            .clicked()
                    } else {
                        button.clicked()
                    }
                })
                .inner
            })
            .inner;
        ui.separator();
        if self.entries.is_empty() {
            ui.label(RichText::new("No status changes yet").weak());
            return;
        }

        let mut page_scroll = 0.0;
        let mut move_focus = false;
        let mut focus_row = focused && self.initial_focus_pending;
        if focused {
            self.initial_focus_pending = false;
            let previous = self.selected;
            let copy_input = ui.input_mut(|input| {
                let up = input.count_and_consume_key(Modifiers::NONE, Key::ArrowUp);
                let down = input.count_and_consume_key(Modifiers::NONE, Key::ArrowDown);
                move_focus = up > 0 || down > 0;
                let last = self.entries.len() - 1;
                self.selected = if input.consume_key(Modifiers::NONE, Key::Home) {
                    0
                } else if input.consume_key(Modifiers::NONE, Key::End) {
                    last
                } else {
                    self.selected
                        .saturating_sub(up)
                        .saturating_add(down)
                        .min(last)
                };
                page_scroll = input.count_and_consume_key(Modifiers::NONE, Key::PageDown) as f32
                    - input.count_and_consume_key(Modifiers::NONE, Key::PageUp) as f32;
                super::normalize_text_edit_shortcut_events(input, shortcuts, false);
                let accept = consume_dialog_action(input, shortcuts, |action| {
                    action == ShortcutAction::AcceptDialog
                });
                let copy_key = copy_shortcut.is_some_and(|chord| input.consume_shortcut(&chord));
                let mut copy = accept.is_some() || copy_key;
                input.events.retain(|event| {
                    if *event == egui::Event::Copy {
                        copy = true;
                        false
                    } else {
                        true
                    }
                });
                copy
            });
            copy |= copy_input;
            if move_focus {
                ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
            }
            if previous != self.selected {
                self.detail_scroll = 0.0;
                focus_row = true;
            }
        }

        if ui.available_width() >= SIDE_BY_SIDE_MIN {
            ui.columns(2, |columns| {
                let height = columns[0].available_height();
                self.list(&mut columns[0], height, focus_row);
                self.detail(&mut columns[1], focus_row, page_scroll);
            });
        } else {
            let list_height = (ui.available_height() * 0.52)
                .max(STATUS_LOG_ROW_HEIGHT)
                .min(self.len() as f32 * (STATUS_LOG_ROW_HEIGHT + ui.spacing().item_spacing.y));
            self.list(ui, list_height, focus_row);
            ui.separator();
            self.detail(ui, focus_row, page_scroll);
        }
        if copy {
            self.copy_selected(ui.ctx());
        }
    }

    fn list(&mut self, ui: &mut egui::Ui, list_height: f32, focus_row: bool) {
        egui::ScrollArea::vertical()
            .id_salt("status-entries")
            .max_height(list_height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (index, entry) in self.entries.iter().enumerate() {
                    let selected = index == self.selected;
                    let response = ui.push_id(index, |ui| show_row(ui, entry, selected)).inner;
                    if selected && focus_row {
                        response.request_focus();
                        response.scroll_to_me(None);
                    }
                    if response.clicked() {
                        if !selected {
                            self.selected = index;
                            self.detail_scroll = 0.0;
                            self.initial_focus_pending = true;
                            ui.ctx().request_repaint();
                        }
                        response.request_focus();
                    }
                }
            });
    }

    fn detail(&mut self, ui: &mut egui::Ui, focus_row: bool, page_scroll: f32) {
        let entry = &self.entries[self.selected];
        let mut detail = egui::ScrollArea::vertical()
            .id_salt("status-detail")
            .max_height(ui.available_height().max(1.0))
            .auto_shrink([false, false]);
        if focus_row || self.initial_focus_pending || page_scroll != 0.0 {
            detail = detail.vertical_scroll_offset(
                (self.detail_scroll + page_scroll * ui.available_height()).max(0.0),
            );
        }
        self.detail_scroll = detail
            .show(ui, |ui| {
                if let Some(trigger) = &entry.input {
                    ui.weak(trigger);
                }
                ui.add(egui::Label::new(&entry.detail).wrap().selectable(false));
            })
            .state
            .offset
            .y;
    }
}

fn show_row(ui: &mut egui::Ui, entry: &StatusLogEntry, selected: bool) -> egui::Response {
    let color = notice_color(entry.kind, ui.ctx());
    let background = if selected {
        ui.visuals().selection.bg_fill
    } else {
        egui::Color32::TRANSPARENT
    };
    let row = egui::Frame::new()
        .fill(background)
        .corner_radius(3.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                static_icon(
                    ui,
                    match entry.kind {
                        NoticeKind::Success => UiIcon::Check,
                        NoticeKind::Error => UiIcon::Warning,
                        NoticeKind::Info => UiIcon::Waiting,
                    },
                    color,
                );
                let detail_width = (ui.available_width()
                    - STATUS_LOG_TIMESTAMP_WIDTH
                    - ui.spacing().item_spacing.x)
                    .max(1.0);
                ui.add_sized(
                    [detail_width, STATUS_LOG_ROW_HEIGHT],
                    egui::Label::new(
                        RichText::new(&entry.detail)
                            .size(theme::TYPE.supporting)
                            .color(color),
                    )
                    .truncate()
                    .selectable(false),
                );
                ui.add_sized(
                    [STATUS_LOG_TIMESTAMP_WIDTH, STATUS_LOG_ROW_HEIGHT],
                    egui::Label::new(
                        RichText::new(&entry.timestamp)
                            .size(theme::TYPE.supporting)
                            .weak(),
                    )
                    .halign(Align::RIGHT)
                    .selectable(false),
                );
            });
        });
    let response = row.response.interact(if selected {
        Sense::click()
    } else {
        Sense::CLICK
    });
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            true,
            selected,
            &entry.detail,
        )
    });
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shortcuts::{ShortcutChord, ShortcutOverrides};
    use egui_kittest::Harness;

    fn harness(
        entries: &VecDeque<StatusLogEntry>,
        shortcuts: ShortcutBindings,
    ) -> Harness<'static, History> {
        Harness::builder()
            .with_size(egui::vec2(360.0, 250.0))
            .build_ui_state(
                move |ui, history| history.show(ui, true, &shortcuts),
                History::new(entries),
            )
    }

    fn copied(harness: &Harness<'_, History>, expected: &str) -> bool {
        harness.output().platform_output.commands.iter().any(
            |command| matches!(command, egui::OutputCommand::CopyText(text) if text == expected),
        )
    }

    // Inspect clipboard output from the key-down frame before advancing to release.
    fn press_for_clipboard(
        harness: &mut Harness<'_, History>,
        modifiers: Modifiers,
        key: Key,
        expected: &str,
    ) -> bool {
        let event = |pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        harness.event(event(true));
        harness.step();
        let copied = copied(harness, expected);
        harness.event(event(false));
        harness.step();
        copied
    }

    #[test]
    fn action_gestures_use_shortcuts_without_recording_text_or_paste_payloads() {
        let ctx = egui::Context::default();
        for (event, expected) in [
            (egui::Event::Text("private".into()), None),
            (egui::Event::Paste("private".into()), Some("Paste")),
            (
                egui::Event::Key {
                    key: Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                },
                None,
            ),
        ] {
            ctx.run_ui(
                egui::RawInput {
                    events: vec![event],
                    ..Default::default()
                },
                |ui| {
                    assert_eq!(gesture(ui.ctx()).as_deref(), expected);
                },
            )
            .textures_delta
            .clear();
        }
    }

    #[test]
    fn status_history_keyboard_navigation_copies_the_full_selected_message() {
        let full_message = "A long error message that wraps inside the detail pane. ".repeat(30);
        let entries = VecDeque::from([
            StatusLogEntry {
                input: None,
                timestamp: "09:41:12Z".into(),
                detail: "Newest status".into(),
                kind: NoticeKind::Info,
                overlay_since: None,
            },
            StatusLogEntry {
                input: None,
                timestamp: "09:41:11Z".into(),
                detail: "Another status".into(),
                kind: NoticeKind::Success,
                overlay_since: None,
            },
            StatusLogEntry {
                input: None,
                timestamp: "09:41:10Z".into(),
                detail: full_message.clone(),
                kind: NoticeKind::Error,
                overlay_since: None,
            },
        ]);
        let mut harness = harness(&entries, ShortcutBindings::current_defaults());
        harness.run();
        assert_eq!(harness.state().selected, 0);

        for (key, selected) in [
            (Key::ArrowDown, 1),
            (Key::ArrowUp, 0),
            (Key::ArrowUp, 0),
            (Key::End, 2),
            (Key::Home, 0),
            (Key::End, 2),
        ] {
            harness.key_press(key);
            harness.run();
            assert_eq!(harness.state().selected, selected);
        }

        harness.key_press(Key::PageDown);
        harness.run();
        assert!(harness.state().detail_scroll > 0.0);
        assert!(press_for_clipboard(
            &mut harness,
            Modifiers::NONE,
            Key::Enter,
            &full_message,
        ));
    }

    #[test]
    fn status_history_copies_via_configured_accept_and_copy() {
        let entries = VecDeque::from([StatusLogEntry {
            input: None,
            timestamp: "09:41:12Z".into(),
            detail: "Git status".into(),
            kind: NoticeKind::Info,
            overlay_since: None,
        }]);
        let mut overrides = ShortcutOverrides::default();
        overrides.set(
            ShortcutAction::AcceptDialog,
            Some(ShortcutChord::parse("Primary+Enter").unwrap()),
        );
        overrides.set(
            ShortcutAction::Copy,
            Some(ShortcutChord::parse("Primary+Alt+Shift+U").unwrap()),
        );
        let shortcuts = ShortcutBindings::current(&overrides);
        let accept = shortcuts.egui(ShortcutAction::AcceptDialog).unwrap();
        let copy = shortcuts.egui(ShortcutAction::Copy).unwrap();
        let mut harness = harness(&entries, shortcuts);
        harness.run();

        assert!(!press_for_clipboard(
            &mut harness,
            Modifiers::NONE,
            Key::Enter,
            "Git status",
        ));
        for chord in [accept, copy] {
            assert!(press_for_clipboard(
                &mut harness,
                chord.modifiers,
                chord.logical_key,
                "Git status",
            ));
        }
    }
}
