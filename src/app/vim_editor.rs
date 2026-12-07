//! Source-editor integration for the Vim key interpreter.
mod panels;
#[cfg(test)]
mod tests;

use super::*;
use std::collections::VecDeque;
use tiptoptyp_core::document::{EditorHistoryInput, EditorStroke};
use vim::{Action, Key, Mode, Outcome, Prompt, ScrollPosition};

#[derive(Default)]
pub(super) struct Editor {
    state: vim::State,
    tab: Option<u64>,
    deferred: VecDeque<Input>,
    prompt: Option<CommandLine>,
    search: Option<Search>,
    reveal: Option<Reveal>,
    visual_selection: Option<SelectionOwner>,
    panel_prefix: Option<panels::PanelPrefix>,
}

#[derive(Clone, Copy)]
struct SelectionOwner {
    document: DocumentKey,
    cursor: CCursorRange,
}

impl SelectionOwner {
    fn agrees(self, document: DocumentKey, cursor: CCursorRange) -> bool {
        self.document == document
            && self.cursor.primary.index == cursor.primary.index
            && self.cursor.secondary.index == cursor.secondary.index
    }
}

enum Input {
    Native(egui::Event),
    Key(Key, bool),
}

struct CommandLine {
    kind: Prompt,
    text: String,
    request_focus: bool,
}

struct Search {
    text: String,
    pattern: regex::Regex,
    backward: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Reveal {
    pub(super) at: usize,
    pub(super) align: Option<Align>,
}

impl Editor {
    pub(super) fn reset_document(&mut self) {
        self.state.reset();
        self.tab = None;
        self.deferred.clear();
        self.prompt = None;
        self.reveal = None;
        self.visual_selection = None;
    }

    pub(super) fn suppresses_text_edit(&self) -> bool {
        self.prompt.is_none()
    }

    pub(super) fn take_reveal(&mut self) -> Option<Reveal> {
        self.reveal.take()
    }
}

impl EditorApp {
    pub(super) fn toggle_vim_mode(&mut self, context: &egui::Context) {
        let mut settings = self
            .pending_settings
            .clone()
            .unwrap_or_else(|| self.settings.clone());
        settings.vim_mode = !settings.vim_mode;
        let message = if settings.vim_mode {
            "Enabled Vim mode"
        } else {
            "Disabled Vim mode"
        };
        self.queue_settings(settings, context);
        self.report_action(NoticeKind::Info, message);
    }

    pub(super) fn vim_source_mode(&self) -> Option<Mode> {
        (self.settings.vim_mode
            && !self.tabs.is_empty()
            && self.document().kind().is_editable()
            && self.view_mode.shows_code())
        .then(|| self.vim_editor.state.mode())
    }

    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn vim_mode_name(&self) -> Option<&'static str> {
        self.vim_source_mode().map(|mode| match mode {
            Mode::Normal => "normal",
            Mode::Insert => "insert",
            Mode::Visual => "visual",
            Mode::VisualLine => "visual_line",
            Mode::Replace => "replace",
        })
    }

    pub(super) fn handle_vim_input(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
        source_focused: bool,
    ) {
        if self.vim_source_mode().is_none() {
            if self.vim_editor.tab.is_some() {
                self.vim_editor = vim_editor::Editor::default();
            }
            return;
        }

        let tab = self.tabs.active_id();
        if tab != self.vim_editor.tab {
            self.vim_editor.reset_document();
            self.vim_editor.tab = tab;
        }

        if let Some(selection) = self.vim_editor.visual_selection
            && !selection.agrees(self.document().key(), self.vim_widget_cursor(context))
        {
            self.vim_editor.state.retire_external_selection();
            self.vim_editor.visual_selection = None;
        }

        if !source_focused
            || !context.input(|input| input.focused)
            || self.source_edit_blocked()
            || self.document_flow_busy()
            || self.process_close_pending()
            || self.app_popup.is_some()
            || self.document_diff.is_some()
            || self.vim_editor.prompt.is_some()
        {
            self.vim_editor.state.cancel_pending();
            self.vim_editor.deferred.clear();
            return;
        }

        let now = Instant::now();
        let expired = self
            .vim_editor
            .state
            .pending_deadline()
            .is_some_and(|deadline| deadline <= now);
        if !expired
            && self.vim_editor.deferred.is_empty()
            && !context.input(|input| input.events.iter().any(typing_event))
        {
            return;
        }

        let mut events = std::mem::take(&mut self.vim_editor.deferred);
        if expired {
            for key in self.vim_editor.state.flush_mapping().into_iter().rev() {
                events.push_front(Input::Key(key, true));
            }
        }
        let native = context.input_mut(|input| std::mem::take(&mut input.events));
        events.extend(native.into_iter().map(Input::Native));

        let mut forwarded = Vec::new();
        let mut native_cursor_change = false;
        let insert_mappings = self
            .settings
            .vim_key_bindings
            .keys()
            .any(|mapping| mapping.starts_with("insert:"));

        while let Some(input) = events.pop_front() {
            let mode = self.vim_editor.state.mode();
            let (key, replay, native) = match input {
                Input::Native(egui::Event::Text(text))
                    if mode == Mode::Insert && !insert_mappings =>
                {
                    forwarded.push(egui::Event::Text(text));
                    native_cursor_change = true;
                    continue;
                }
                Input::Native(egui::Event::Text(text)) => {
                    for character in text.chars().rev() {
                        events.push_front(Input::Key(Key::Char(character), false));
                    }
                    continue;
                }
                Input::Native(egui::Event::Ime(egui::ImeEvent::Commit(text)))
                    if mode == Mode::Replace =>
                {
                    for character in text.chars().rev() {
                        events.push_front(Input::Key(Key::Char(character), false));
                    }
                    continue;
                }
                Input::Native(event) => {
                    let Some(key) = self.vim_event_key(&event) else {
                        if mode == Mode::Insert || !modal_text_event(&event) {
                            native_cursor_change |= cursor_changing_event(&event);
                            forwarded.push(event);
                        }
                        continue;
                    };
                    (key, false, Some(event))
                }
                Input::Key(key, replay) => (key, replay, None),
            };

            if mode == Mode::Insert
                && self
                    .vim_editor
                    .state
                    .forwards_insert_key(key, &self.settings.vim_key_bindings)
            {
                if let Some(event) = native.or_else(|| native_event(key)) {
                    native_cursor_change |= cursor_changing_event(&event);
                    forwarded.push(event);
                }
                continue;
            }

            // A stock TextEdit event already admitted in this pass changes the
            // origin of a later modal command. Read the updated cursor next pass.
            if native_cursor_change {
                events.push_front(native.map_or(Input::Key(key, replay), Input::Native));
                break;
            }

            let cursor = self.vim_widget_cursor(context);
            let document = &self.tabs.current_record().document;
            let outcome = if replay {
                self.vim_editor.state.dispatch(
                    key,
                    document.source(),
                    document.key(),
                    cursor.primary.index.0,
                )
            } else {
                self.vim_editor.state.input(
                    key,
                    document.source(),
                    document.key(),
                    cursor.primary.index.0,
                    &self.settings.vim_key_bindings,
                )
            };
            if mode != self.vim_editor.state.mode() {
                self.editor_completion = None;
                self.snippet_session = None;
                self.auto_pair_input.cancel();
                // Mode changes settle any open typing run.
                if matches!(mode, Mode::Insert | Mode::Replace)
                    || matches!(self.vim_editor.state.mode(), Mode::Insert | Mode::Replace)
                {
                    self.document_mut().edit(cursor, |_| {});
                }
                context.request_repaint();
            }
            match outcome {
                Outcome::Pass => {
                    if let Some(event) = native.or_else(|| native_event(key)) {
                        native_cursor_change |= cursor_changing_event(&event);
                        forwarded.push(event);
                    }
                }
                Outcome::Handled => {}
                Outcome::Replay(keys) => {
                    for key in keys.into_iter().rev() {
                        events.push_front(Input::Key(key, true));
                    }
                }
                Outcome::Select { anchor, head } => {
                    self.set_vim_selection(context, anchor, head, None);
                }
                Outcome::Edit {
                    range,
                    replacement,
                    cursor: after,
                } => self.apply_vim_edit(context, cursor, range, &replacement, after),
                Outcome::Action(Action::Pane(direction)) => {
                    if self.move_vim_panel(context, panels::Panel::Source, direction) {
                        events.clear();
                        break;
                    }
                }
                Outcome::Action(action) => self.execute_vim_action(context, frame, action),
            }

            if self.tabs.active_id() != tab
                || self.vim_editor.prompt.is_some()
                || self.document_flow_busy()
                || self.process_close_pending()
            {
                // Printable keys belonging to a new command line are passed to
                // the newly focused field. Commands never spill into another tab.
                if self.vim_editor.prompt.is_some() {
                    forwarded.extend(events.drain(..).filter_map(Input::into_event));
                } else {
                    events.clear();
                }
                break;
            }
        }

        self.vim_editor.deferred = events;
        if !self.vim_editor.deferred.is_empty() {
            context.request_repaint();
        }
        if let Some(deadline) = self.vim_editor.state.pending_deadline() {
            context.request_repaint_after(deadline.saturating_duration_since(now));
        }
        context.input_mut(|input| input.events = forwarded);
    }

    fn vim_event_key(&self, event: &egui::Event) -> Option<Key> {
        let key = event_key(event)?;
        if let Key::Ctrl(character) = key
            && !self
                .vim_editor
                .state
                .handles_ctrl(character, &self.settings.vim_key_bindings)
        {
            return None;
        }
        Some(key)
    }

    fn vim_widget_cursor(&self, context: &egui::Context) -> CCursorRange {
        egui::text_edit::TextEditState::load(context, source_editor_id(context))
            .and_then(|state| state.cursor.char_range())
            .unwrap_or_else(|| CCursorRange::one(CCursor::new(0)))
    }

    fn vim_relocate(&mut self, context: &egui::Context, at: usize, align: Option<Align>) {
        let document = &self.tabs.current_record().document;
        if let Outcome::Select { anchor, head } =
            self.vim_editor
                .state
                .relocate(document.source(), document.key(), at)
        {
            self.set_vim_selection(context, anchor, head, align);
        }
    }

    fn set_vim_selection(
        &mut self,
        context: &egui::Context,
        anchor: usize,
        active: usize,
        align: Option<Align>,
    ) {
        self.pending_editor_selection = None;
        let cursor = CCursorRange::two(CCursor::new(anchor), CCursor::new(active));
        self.store_clamped_editor_cursor(context, cursor);
        self.vim_editor.visual_selection = matches!(
            self.vim_editor.state.mode(),
            Mode::Visual | Mode::VisualLine
        )
        .then(|| SelectionOwner {
            document: self.document().key(),
            cursor,
        });
        let at = self.vim_editor.state.active_cursor(active);
        self.vim_editor.reveal = Some(Reveal { at, align });
        self.editor_completion = None;
        self.snippet_session = None;
    }

    fn apply_vim_edit(
        &mut self,
        context: &egui::Context,
        cursor: CCursorRange,
        range: Range<usize>,
        replacement: &str,
        after: usize,
    ) {
        if self.source_edit_blocked() {
            return;
        }
        self.prepare_editor_source_data();
        let bytes = self.editor_data.char_range_to_byte(range);
        let previous = self.document().key();
        let input = if matches!(self.vim_editor.state.mode(), Mode::Insert | Mode::Replace) {
            Duration::try_from_secs_f64(context.input(|input| input.time)).map_or(
                EditorHistoryInput::Boundary,
                |at| EditorHistoryInput::Stroke {
                    at,
                    before: Some(cursor.primary.index.0),
                    kind: EditorStroke::Typing,
                },
            )
        } else {
            EditorHistoryInput::Boundary
        };
        self.document_mut()
            .edit_from_editor(cursor, input, |source| {
                source.replace_range(bytes, replacement);
                ((), Some(after))
            });
        if self.document().key() != previous {
            self.mark_edited();
            self.find_bar.search.clear();
        }
        self.set_vim_selection(context, after, after, None);
    }

    fn execute_vim_action(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
        action: Action,
    ) {
        match action {
            Action::Undo(count) => self.step_editor_history(context, false, false, count),
            Action::Redo(count) => self.step_editor_history(context, true, false, count),
            Action::Prompt(kind) => {
                self.vim_editor.prompt = Some(CommandLine {
                    kind,
                    text: String::new(),
                    request_focus: true,
                });
                context.request_repaint();
            }
            Action::FindNext { reverse } => self.vim_find(context, reverse),
            Action::FindWord { backward } => self.vim_find_word(context, backward),
            Action::Close => self.execute_app_command(AppCommand::CloseTab, context, frame),
            Action::SaveAndClose => self.execute_vim_ex(context, "wq"),
            Action::Tab { backward, count } => self.vim_switch_tab(context, backward, count),
            Action::Diagnostic { backward } => self.vim_diagnostic(context, backward),
            Action::GitHunk { backward } => {
                self.navigate_hunk(context, backward, git_actions::HunkNavigation::Editor);
            }
            Action::Hover => self.toggle_keyboard_tooltip(ShortcutAction::CaretTooltip, context),
            Action::ToggleComment => {
                self.execute_app_command(AppCommand::ToggleComment, context, frame)
            }
            Action::Format => self.execute_app_command(AppCommand::Format, context, frame),
            Action::FoldToggle => self.execute_extra_shortcut(ShortcutAction::ToggleFold, context),
            Action::FoldAll { collapse } => self.execute_extra_shortcut(
                if collapse {
                    ShortcutAction::CollapseAll
                } else {
                    ShortcutAction::ExpandAll
                },
                context,
            ),
            Action::Definition => self.vim_definition(context),
            Action::References => {
                if let Some(key) = self.vim_symbol(context) {
                    self.explorer.reveal_label_references(&key);
                    self.report_action(NoticeKind::Info, format!("Showing references to {key}"));
                    context.request_repaint();
                }
            }
            Action::FileUnderCaret => self.vim_open_path(context),
            Action::Pane(_) => unreachable!("Pane commands transfer input ownership"),
            Action::ScrollTo(position) => {
                let at = self.source_cursor_index(context).unwrap_or(0);
                let align = match position {
                    ScrollPosition::Top => Align::Min,
                    ScrollPosition::Center => Align::Center,
                    ScrollPosition::Bottom => Align::Max,
                };
                self.vim_editor.reveal = Some(Reveal {
                    at,
                    align: Some(align),
                });
            }
            Action::Page {
                backward,
                half,
                count,
            } => self.vim_page(context, backward, half, count),
        }
    }

    fn vim_symbol(&mut self, context: &egui::Context) -> Option<String> {
        let snapshot = self.editor_snapshot(context);
        let cursor = snapshot.cursor.primary.index.0;
        if let Some(reference) = self.editor_data.tex_reference_at(cursor) {
            return Some(reference.key.to_string());
        }
        let byte = self.editor_data.char_to_byte(cursor);
        word_at_byte(&snapshot.source, byte).map(str::to_owned)
    }

    fn vim_definition(&mut self, context: &egui::Context) {
        let Some(word) = self.vim_symbol(context) else {
            return;
        };
        let tags = self
            .project_index
            .tags
            .iter()
            .filter(|entry| entry.label == word)
            .map(|entry| (&entry.path, entry.line));
        let symbols = self
            .project_index
            .symbols
            .iter()
            .filter(|entry| entry.name == word)
            .map(|entry| (&entry.path, entry.line));
        let mut definitions = tags.chain(symbols);
        if let Some((path, line)) = definitions.next()
            && definitions.next().is_none()
        {
            self.navigate_file_location(
                path.clone(),
                None,
                Some((line, 1)),
                "jumping to a definition",
            );
        } else {
            self.report_action(NoticeKind::Info, format!("No unique definition for {word}"));
        }
    }

    fn vim_open_path(&mut self, context: &egui::Context) {
        let Some(source_path) = self.document().path().clone() else {
            return;
        };
        let snapshot = self.editor_snapshot(context);
        let cursor = snapshot.cursor.primary.index.0;
        let resolved =
            self.editor_data
                .literal_asset_target_at(cursor, &source_path, &self.workspace_root);
        if let Some(target) = resolved {
            self.navigate_file_location(
                target.resolved_path,
                None,
                None,
                "opening the file under the caret",
            );
            return;
        }
        let at = self.editor_data.char_to_byte(cursor);
        let part_of_path = |character: char| {
            !character.is_whitespace()
                && !matches!(
                    character,
                    '\'' | '"' | '(' | ')' | '{' | '}' | '[' | ']' | ',' | ';'
                )
        };
        let start = snapshot.source[..at]
            .char_indices()
            .rev()
            .take_while(|(_, character)| part_of_path(*character))
            .last()
            .map_or(at, |(index, _)| index);
        let end = snapshot.source[at..]
            .find(|character| !part_of_path(character))
            .map_or(snapshot.source.len(), |index| at + index);
        let path = source_path
            .parent()
            .unwrap_or(&self.workspace_root)
            .join(&snapshot.source[start..end]);
        if path.is_file() {
            self.navigate_file_location(path, None, None, "opening the file under the caret");
        } else {
            self.report_action(NoticeKind::Info, "No file under the caret");
        }
    }

    fn vim_find_word(&mut self, context: &egui::Context, backward: bool) {
        let Some(word) = self.vim_symbol(context) else {
            return;
        };
        let pattern = format!(r"\b{}\b", regex::escape(&word));
        if let Ok(pattern) = regex::Regex::new(&pattern) {
            self.vim_editor.search = Some(Search {
                text: word,
                pattern,
                backward,
            });
            self.vim_find(context, false);
        }
    }

    fn vim_page(&mut self, context: &egui::Context, backward: bool, half: bool, count: usize) {
        let id = source_editor_id(context).with("resize-anchor");
        let snapshot = context.data(|data| data.get_temp::<editor_scroll::Snapshot>(id));
        let Some(snapshot) = snapshot.filter(|snapshot| snapshot.document == self.document().key())
        else {
            return;
        };
        let cursor = self.source_cursor_index(context).unwrap_or(0);
        let position = snapshot
            .galley
            .pos_from_cursor(CCursor::new(cursor))
            .center();
        let step = snapshot.viewport.height() * if half { 0.5 } else { 1.0 };
        let direction = if backward { -1.0 } else { 1.0 };
        let target = snapshot
            .galley
            .cursor_from_pos(position.to_vec2() + egui::vec2(0.0, step * direction * count as f32));
        self.set_vim_selection(context, target.index.0, target.index.0, Some(Align::Center));
    }

    fn vim_switch_tab(&mut self, context: &egui::Context, backward: bool, count: usize) {
        let Some(current) = self.tabs.active_index() else {
            return;
        };
        let length = self.tabs.len();
        let count = count % length;
        let destination = if backward {
            (current + length - count) % length
        } else {
            (current + count) % length
        };
        if let Some(id) = self.tabs.id_at(destination) {
            self.switch_to_tab(id, context);
        }
    }

    fn vim_diagnostic(&mut self, context: &egui::Context, backward: bool) {
        let cursor = self.editor_snapshot(context).cursor.primary.index.0;
        let current = self.editor_data.line_column_at_char(cursor);
        let candidate = self
            .preview
            .diagnostics
            .iter()
            .chain(&self.preview.editor_diagnostics)
            .filter(|diagnostic| self.diagnostic_targets_current_document(diagnostic))
            .filter_map(|diagnostic| {
                let location = diagnostic.location.as_ref()?;
                Some(((location.line, location.column), diagnostic))
            })
            .filter(|(position, _)| {
                if backward {
                    *position < current
                } else {
                    *position > current
                }
            })
            .min_by(|(a, _), (b, _)| if backward { b.cmp(a) } else { a.cmp(b) })
            .map(|(_, diagnostic)| diagnostic.clone());
        if let Some(diagnostic) = candidate {
            self.jump_to_diagnostic(diagnostic);
        } else {
            self.report_action(NoticeKind::Info, "No diagnostic in that direction");
        }
    }

    fn vim_find(&mut self, context: &egui::Context, reverse: bool) {
        self.prepare_editor_source_data();
        let cursor = self.source_cursor_index(context).unwrap_or(0);
        let byte = self.editor_data.char_to_byte(cursor);
        let Some(search) = self.vim_editor.search.as_ref() else {
            return;
        };
        let source = self.document().source();
        let backward = search.backward ^ reverse;
        let destination = if backward {
            search
                .pattern
                .find_iter(source)
                .map(|matched| matched.start())
                .take_while(|&start| start < byte)
                .last()
                .or_else(|| {
                    search
                        .pattern
                        .find_iter(source)
                        .last()
                        .map(|matched| matched.start())
                })
        } else {
            search
                .pattern
                .find_iter(source)
                .find(|matched| matched.start() > byte)
                .or_else(|| search.pattern.find(source))
                .map(|matched| matched.start())
        };
        if let Some(destination) = destination {
            let at = source[..destination].chars().count();
            self.vim_relocate(context, at, None);
        } else {
            let message = format!("Pattern not found: {}", search.text);
            self.report_action(NoticeKind::Info, message);
        }
    }

    pub(super) fn show_vim_mode_indicator(&self, ui: &mut egui::Ui) {
        let Some(mode) = self.vim_source_mode() else {
            return;
        };
        let _response = vim_mode_badge(ui, mode);
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe("status.vim_mode", &_response);
    }

    pub(super) fn vim_prompt_active(&self) -> bool {
        self.vim_source_mode().is_some() && self.vim_editor.prompt.is_some()
    }

    pub(super) fn show_vim_prompt(&mut self, ui: &mut egui::Ui) {
        let Some(prompt) = self.vim_editor.prompt.as_mut() else {
            return;
        };
        let id = viewport_scoped_id(ui.ctx(), "vim-command-line");
        ui.label(match prompt.kind {
            Prompt::Ex => ":",
            Prompt::Search { backward: false } => "/",
            Prompt::Search { backward: true } => "?",
        });
        if std::mem::take(&mut prompt.request_focus) {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        let shortcuts = self.settings.effective_shortcuts();
        let command = ui.input_mut(|input| {
            crate::shortcuts::consume_dialog_action(input, &shortcuts, |action| {
                matches!(
                    action,
                    ShortcutAction::CancelDialog | ShortcutAction::AcceptDialog
                )
            })
        });
        let cancel = command == Some(ShortcutAction::CancelDialog);
        let submit = command == Some(ShortcutAction::AcceptDialog);
        let response = ui.add(
            egui::TextEdit::singleline(&mut prompt.text)
                .id(id)
                .font(egui::TextStyle::Monospace)
                .desired_width(ui.available_width())
                .char_limit(4_096)
                .event_filter(egui::EventFilter {
                    escape: true,
                    ..egui::EventFilter::default()
                })
                .return_key(None),
        );
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe("vim.prompt", &response);
        if cancel || submit || response.lost_focus() {
            let prompt = self.vim_editor.prompt.take().unwrap();
            if cancel || submit {
                self.focus_source_editor(ui.ctx());
            }
            if submit {
                self.submit_vim_prompt(ui.ctx(), prompt);
            }
        }
    }

    fn submit_vim_prompt(&mut self, context: &egui::Context, prompt: CommandLine) {
        match prompt.kind {
            Prompt::Search { backward } => {
                if prompt.text.is_empty() {
                    if let Some(search) = self.vim_editor.search.as_mut() {
                        search.backward = backward;
                    }
                } else {
                    match regex::Regex::new(&prompt.text) {
                        Ok(pattern) => {
                            self.vim_editor.search = Some(Search {
                                text: prompt.text,
                                pattern,
                                backward,
                            });
                        }
                        Err(error) => {
                            self.report_action(
                                NoticeKind::Error,
                                format!("Invalid Vim search · {error}"),
                            );
                            return;
                        }
                    }
                }
                self.vim_find(context, false);
            }
            Prompt::Ex => self.execute_vim_ex(context, prompt.text.trim()),
        }
    }

    fn execute_vim_ex(&mut self, context: &egui::Context, command: &str) {
        match command {
            "" => {}
            "w" | "write" => {
                self.save_document(None, context);
            }
            "q" | "quit" | "bd" | "bdelete" => {
                self.execute_app_command(AppCommand::CloseTab, context, None);
            }
            "wq" | "x" | "exit" => {
                if (!self.is_dirty() && matches!(command, "x" | "exit"))
                    || self.save_document(None, context)
                {
                    self.execute_app_command(AppCommand::CloseTab, context, None);
                }
            }
            "qa" | "qall" => crate::windowing::queue_process_quit(context),
            "bn" | "bnext" | "tabnext" => self.vim_switch_tab(context, false, 1),
            "bp" | "bprev" | "bprevious" | "tabprevious" => self.vim_switch_tab(context, true, 1),
            "e" | "edit" => self.open_dialog(),
            "make" => self.compile_pdf(None),
            "format" => self.request_format_document(),
            "autofix" => self.begin_autofix(context),
            "noh" | "nohlsearch" => {
                self.find_bar.close();
            }
            "set novim" => self.toggle_vim_mode(context),
            _ if command.bytes().all(|byte| byte.is_ascii_digit()) => {
                let line = command.parse::<usize>().unwrap_or(usize::MAX).max(1);
                let at = char_index_at_line_column(self.document().source(), line, 1);
                self.set_vim_selection(context, at, at, None);
            }
            _ => {
                if let Some(path) = command
                    .strip_prefix("e ")
                    .or_else(|| command.strip_prefix("edit "))
                {
                    let folder = self
                        .document()
                        .path()
                        .as_deref()
                        .and_then(Path::parent)
                        .unwrap_or(&self.workspace_root);
                    self.navigate_file_location(
                        folder.join(path.trim()),
                        None,
                        None,
                        "opening a file from Vim",
                    );
                } else {
                    self.report_action(
                        NoticeKind::Error,
                        format!("Unknown Vim command · :{command}"),
                    );
                }
            }
        }
    }
}

impl Input {
    fn into_event(self) -> Option<egui::Event> {
        match self {
            Self::Native(event) => Some(event),
            Self::Key(key, _) => native_event(key),
        }
    }
}

fn typing_event(event: &egui::Event) -> bool {
    matches!(
        event,
        egui::Event::Text(_)
            | egui::Event::Key { .. }
            | egui::Event::Ime(_)
            | egui::Event::Paste(_)
    )
}

fn cursor_changing_event(event: &egui::Event) -> bool {
    matches!(
        event,
        egui::Event::Text(_)
            | egui::Event::Paste(_)
            | egui::Event::Cut
            | egui::Event::Ime(_)
            | egui::Event::Key {
                pressed: true,
                key: egui::Key::ArrowLeft
                    | egui::Key::ArrowRight
                    | egui::Key::ArrowUp
                    | egui::Key::ArrowDown
                    | egui::Key::Home
                    | egui::Key::End
                    | egui::Key::Delete
                    | egui::Key::Backspace
                    | egui::Key::Enter
                    | egui::Key::Tab,
                ..
            }
    )
}

fn modal_text_event(event: &egui::Event) -> bool {
    match event {
        egui::Event::Ime(_) => true,
        egui::Event::Key {
            key: egui::Key::Delete | egui::Key::PageUp | egui::Key::PageDown | egui::Key::Space,
            modifiers,
            ..
        } => !modifiers.command && !modifiers.alt,
        _ => false,
    }
}

fn native_event(key: Key) -> Option<egui::Event> {
    use egui::Key as GuiKey;
    let key = match key {
        Key::Char(character) => return Some(egui::Event::Text(character.to_string())),
        Key::Escape => GuiKey::Escape,
        Key::Enter => GuiKey::Enter,
        Key::Tab => GuiKey::Tab,
        Key::Backspace => GuiKey::Backspace,
        Key::Left => GuiKey::ArrowLeft,
        Key::Right => GuiKey::ArrowRight,
        Key::Up => GuiKey::ArrowUp,
        Key::Down => GuiKey::ArrowDown,
        Key::Home => GuiKey::Home,
        Key::End => GuiKey::End,
        Key::Ctrl(_) => return None,
    };
    Some(egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    })
}

fn word_at_byte(source: &str, at: usize) -> Option<&str> {
    let part = |character: char| character.is_alphanumeric() || "_-:".contains(character);
    let start = source[..at]
        .char_indices()
        .rev()
        .take_while(|(_, character)| part(*character))
        .last()
        .map_or(at, |(index, _)| index);
    let end = at
        + source[at..]
            .find(|character| !part(character))
            .unwrap_or(source.len() - at);
    (start < end).then(|| &source[start..end])
}

fn vim_mode_badge(ui: &mut egui::Ui, mode: Mode) -> egui::Response {
    let palette = theme::palette(ui.ctx());
    let color = match mode {
        Mode::Normal => palette.info,
        Mode::Insert => palette.success,
        Mode::Visual => palette.accent,
        Mode::VisualLine => palette.warning,
        Mode::Replace => palette.error,
    };
    let label = |mode: Mode| {
        RichText::new(mode.label())
            .strong()
            .size(theme::TYPE.supporting)
    };
    let size = Mode::ALL
        .into_iter()
        .map(|mode| {
            egui::WidgetText::from(label(mode))
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Extend),
                    f32::INFINITY,
                    egui::FontSelection::Default,
                )
                .size()
        })
        .fold(Vec2::ZERO, Vec2::max);
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(5, 0))
        .corner_radius(3)
        .fill(color.gamma_multiply(0.17))
        .show(ui, |ui| {
            ui.set_min_width(size.x);
            ui.add_sized(
                size,
                egui::Label::new(label(mode).color(color))
                    .extend()
                    .halign(Align::Center),
            );
        })
        .response
}

fn event_key(event: &egui::Event) -> Option<Key> {
    use egui::Key as GuiKey;
    let egui::Event::Key {
        key,
        modifiers,
        pressed: true,
        ..
    } = *event
    else {
        return None;
    };
    if modifiers.mac_cmd || modifiers.alt || (modifiers.ctrl && modifiers.shift) {
        return None;
    }
    if modifiers.ctrl {
        let character = match key {
            GuiKey::OpenBracket => '[',
            _ => {
                let mut characters = key.name().chars();
                let character = characters.next()?;
                if characters.next().is_some() || !character.is_ascii_alphabetic() {
                    return None;
                }
                character.to_ascii_lowercase()
            }
        };
        return Some(Key::Ctrl(character));
    }
    if modifiers.command {
        return None;
    }
    Some(match key {
        GuiKey::Escape => Key::Escape,
        GuiKey::Enter => Key::Enter,
        GuiKey::Tab => Key::Tab,
        GuiKey::Backspace => Key::Backspace,
        GuiKey::ArrowLeft => Key::Left,
        GuiKey::ArrowRight => Key::Right,
        GuiKey::ArrowUp => Key::Up,
        GuiKey::ArrowDown => Key::Down,
        GuiKey::Home => Key::Home,
        GuiKey::End => Key::End,
        _ => return None,
    })
}
