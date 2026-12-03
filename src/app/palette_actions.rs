//! Command-palette admission and execution reuse the ordinary command paths.
use super::*;
use crate::tex::autofix::Rule;
use command_palette::{Command, MathConversion};

#[derive(Clone, Copy, Debug)]
pub(super) struct Origin {
    viewport: egui::ViewportId,
    focus: Option<egui::Id>,
    terminal: bool,
    preview: Option<preview_controls::Target>,
    tex_mode: bool,
}

/// A palette editor command owns the exact source context that opened it.
#[derive(Clone, Debug)]
pub(super) struct EditorContext {
    tab: u64,
    document: DocumentKey,
    refactor: Option<tex_refactor::Target>,
    available: Vec<tex_refactor::Operation>,
    link: Option<String>,
    selection: Option<liquid::BoundSelection>,
    diagnostic: Option<Arc<diagnostic_fix::BoundDiagnostic>>,
    math: Option<crate::math_conversion::Target>,
}

impl EditorContext {
    fn capture(app: &mut EditorApp, context: &egui::Context) -> Option<Self> {
        let tab = app.tabs.active_id()?;
        app.prepare_editor_source_data();
        let kind = app.document().kind();
        let snapshot = app.document().snapshot();
        let document = snapshot.key();
        let cursor = egui::text_edit::TextEditState::load(context, source_editor_id(context))
            .and_then(|state| state.cursor.char_range());
        let character = cursor.map(|cursor| cursor.primary.index.0);
        let refactor = app.tex_refactor_target_at_cursor(context);
        let available = refactor
            .as_ref()
            .map_or_else(Vec::new, |target| app.tex_refactor_actions(target));
        let link = character
            .filter(|_| kind.is_typst_or_tex())
            .and_then(|character| editor_web_link_at(&mut app.editor_data, character));
        let can_edit = !app.source_edit_blocked();
        let diagnostic = character.filter(|_| can_edit).and_then(|char_index| {
            app.diagnostic_fix_at_source(preview_jump::SourceLocation {
                key: document,
                char_index,
            })
        });
        let selection = cursor
            .filter(|_| can_edit && !app.liquid.busy())
            .and_then(|cursor| liquid::BoundSelection::new(snapshot.clone(), kind, cursor));
        let math = character
            .filter(|_| can_edit)
            .and_then(|character| {
                crate::math_conversion::Target::at(snapshot.source(), character, kind)
            })
            .map(|target| target.bind_document(document));
        Some(Self {
            tab,
            document,
            refactor,
            available,
            link,
            selection,
            diagnostic,
            math,
        })
    }

    fn refactor_unavailable(
        captured: Option<&Self>,
        operation: tex_refactor::Operation,
    ) -> Option<&'static str> {
        use tex_refactor::Operation as Op;
        let Some(captured) = captured.filter(|captured| captured.refactor.is_some()) else {
            return Some("Open an editable TeX document and place the cursor in the source.");
        };
        if captured.available.contains(&operation) {
            return None;
        }
        Some(match operation {
            Op::Inline | Op::InlineAll => "Place the cursor on a command that can be inlined.",
            Op::Extract => "Select TeX source to extract into a command.",
            Op::ToggleArrow => "Place the cursor on supported arrow notation.",
            Op::UnusedLabels => "No unused labels can be commented out.",
            Op::UnnumberUnused => "No unused labels can be unnumbered safely.",
            Op::AddLabel => "Place the cursor on an unlabeled numbered item.",
            Op::AddLabels => "Check the project index and look for unlabeled numbered items.",
            Op::ConvertReference => {
                "Compile the TeX project and place the cursor on a resolvable numbered reference."
            }
        })
    }

    fn editor_unavailable(captured: Option<&Self>, command: Command) -> Option<&'static str> {
        match command {
            Command::TexRefactor(operation) => Self::refactor_unavailable(captured, operation),
            Command::OpenLink if !captured.is_some_and(|target| target.link.is_some()) => {
                Some("Place the cursor on a source link.")
            }
            Command::CheckSelection
                if !captured.is_some_and(|target| target.selection.is_some()) =>
            {
                Some("Select text in an editable Typst or TeX document.")
            }
            Command::SuggestFix if !captured.is_some_and(|target| target.diagnostic.is_some()) => {
                Some("Place the cursor on a diagnostic that supports suggested fixes.")
            }
            Command::ConvertMath(conversion)
                if captured
                    .and_then(|target| target.math.as_ref())
                    .and_then(|target| conversion.choice(target))
                    .is_none() =>
            {
                Some("Place the cursor in a formula that can use this format.")
            }
            _ => None,
        }
    }

    pub(super) fn action(&self, command: Command) -> Option<AppPopupAction> {
        let action = match command {
            Command::TexRefactor(operation) if self.available.contains(&operation) => {
                EditorMenuAction::Refactor(self.refactor.clone()?, operation)
            }
            Command::OpenLink => EditorMenuAction::OpenLink(self.link.clone()?),
            Command::CheckSelection => EditorMenuAction::Liquid(self.selection.clone()?),
            Command::SuggestFix => {
                EditorMenuAction::SuggestFix(Box::new((**self.diagnostic.as_ref()?).clone()))
            }
            Command::ConvertMath(conversion) => {
                let math = self.math.as_ref()?;
                EditorMenuAction::ConvertMath(math.clone(), conversion.choice(math)?.into())
            }
            _ => return None,
        };
        Some(AppPopupAction::PaletteEditor {
            tab: self.tab,
            document: self.document,
            action,
        })
    }

    pub(super) fn autofix(&self, rule: Rule) -> AppPopupAction {
        AppPopupAction::PaletteAutofix {
            tab: self.tab,
            document: self.document,
            rule,
        }
    }
}

fn refactor_aliases(operation: tex_refactor::Operation) -> &'static str {
    use tex_refactor::Operation as Op;
    match operation {
        Op::Inline => "macro expand definition refactor",
        Op::InlineAll => "macro expand occurrences usages refactor",
        Op::Extract => "selection newcommand macro define refactor",
        Op::ToggleArrow => "vector arrow notation overrightarrow vec refactor",
        Op::UnusedLabels => "label unused unreferenced comment remove cleanup",
        Op::UnnumberUnused => "label unused unreferenced equation number cleanup",
        Op::AddLabel => "label insert equation heading figure table cross reference",
        Op::AddLabels => "label insert all missing equation heading figure table cross reference",
        Op::ConvertReference => {
            "label numbered reference convert hardcoded ref eqref cross reference"
        }
    }
}

fn editor_commands() -> impl Iterator<Item = (Command, &'static str, &'static str, &'static str)> {
    [
        (
            Command::OpenLink,
            "Open link in browser",
            "Editor",
            "url hyperlink",
        ),
        (
            Command::CheckSelection,
            liquid::MENU_LABEL,
            "Editor",
            "grammar spelling proofread",
        ),
        (
            Command::SuggestFix,
            diagnostic_fix::MENU_LABEL,
            "Editor",
            "diagnostic language model",
        ),
    ]
    .into_iter()
    .chain(tex_refactor::Operation::ALL.into_iter().map(|operation| {
        (
            Command::TexRefactor(operation),
            operation.label(),
            "TeX refactor",
            refactor_aliases(operation),
        )
    }))
    .chain(MathConversion::ALL.into_iter().map(|conversion| {
        let (label, choice, _) = conversion.labels();
        (Command::ConvertMath(conversion), label, "Math", choice)
    }))
}

const EXTRA: &[ShortcutAction] = &[
    ShortcutAction::Compile,
    ShortcutAction::ToggleCompilation,
    ShortcutAction::KeyboardShortcuts,
    ShortcutAction::NextTab,
    ShortcutAction::PreviousTab,
    ShortcutAction::ToggleTexMode,
    ShortcutAction::UseTabForPreview,
    ShortcutAction::ToggleFold,
    ShortcutAction::CollapseAll,
    ShortcutAction::ExpandAll,
    ShortcutAction::FindNext,
    ShortcutAction::FindPrevious,
    ShortcutAction::ReplaceOne,
    ShortcutAction::ReplaceAll,
    ShortcutAction::ToggleFindCase,
    ShortcutAction::ToggleFindRegex,
    ShortcutAction::ExplorerSearch,
    ShortcutAction::RefreshWorkspace,
    ShortcutAction::StatusHistory,
    ShortcutAction::ToggleLineWrap,
    ShortcutAction::ToggleLineNumbers,
    ShortcutAction::ToggleStickyContext,
    ShortcutAction::UiScaleIn,
    ShortcutAction::UiScaleOut,
    ShortcutAction::UiScaleReset,
    ShortcutAction::PreviewZoomIn,
    ShortcutAction::PreviewZoomOut,
    ShortcutAction::PreviewZoomReset,
    ShortcutAction::PreviewPreviousPage,
    ShortcutAction::PreviewNextPage,
    ShortcutAction::PreviewFitWidth,
    ShortcutAction::PreviousHunk,
    ShortcutAction::NextHunk,
    ShortcutAction::Minimize,
    ShortcutAction::ToggleFullscreen,
    ShortcutAction::CaptureUi,
    ShortcutAction::CaretTooltip,
    ShortcutAction::CloseWindow,
    ShortcutAction::Complete,
    ShortcutAction::EditMenu,
    ShortcutAction::FileMenu,
    ShortcutAction::PointerTooltip,
    ShortcutAction::RevertHunk,
    ShortcutAction::StageHunk,
    ShortcutAction::UnstageHunk,
    ShortcutAction::ViewMenu,
    ShortcutAction::WindowColor,
];

impl EditorApp {
    pub(super) fn command_palette_visible(&self) -> bool {
        matches!(self.app_popup, Some(AppPopup::CommandPalette { .. }))
    }

    pub(super) fn palette_holds_find(&self, context: &egui::Context) -> bool {
        self.command_palette_visible()
            && self.command_palette_origin.is_some_and(|origin| {
                origin.viewport == scoped_child_viewport_id(context, find_bar::VIEWPORT_SALT)
            })
            && focused_input_viewport(context)
                == scoped_child_viewport_id(context, "tiptoptyp-popup-overlay")
    }

    fn palette_origin(&self, context: &egui::Context) -> Origin {
        let mut viewport = focused_input_viewport(context);
        if viewport == scoped_child_viewport_id(context, "tiptoptyp-popup-overlay") {
            viewport = context.viewport_id();
        }
        Origin {
            viewport,
            focus: (viewport == context.viewport_id())
                .then(|| context.memory(|memory| memory.focused()))
                .flatten(),
            terminal: self.terminal_focused(context, viewport),
            preview: self.focused_preview_target(context),
            tex_mode: self.document().config().is_some(),
        }
    }

    fn palette_admitted(&self, context: &egui::Context) -> bool {
        let focused = focused_input_viewport(context);
        !self.document_flow_busy()
            && !self.process_close_pending()
            && !self.typst_overrides_visible
            && !self.workspace_chooser_visible
            && (focused == context.viewport_id()
                || focused == scoped_child_viewport_id(context, "preview-window")
                || focused == scoped_child_viewport_id(context, find_bar::VIEWPORT_SALT)
                || focused == scoped_child_viewport_id(context, preview_controls::SALT)
                || focused
                    == crate::child_view::child_viewport_id(
                        scoped_child_viewport_id(context, "preview-window"),
                        preview_controls::SALT,
                    )
                || focused == scoped_child_viewport_id(context, "tiptoptyp-popup-overlay"))
    }

    pub(super) fn toggle_command_palette(&mut self, context: &egui::Context) {
        if self.command_palette_visible() {
            self.dismiss_command_palette(context, true);
            return;
        }
        if !self.palette_admitted(context) {
            return;
        }
        let mut origin = self.palette_origin(context);
        origin.tex_mode = self.tex_mode_available();
        let bounds = context.content_rect();
        let anchor = Pos2::new(
            ((bounds.width() - 600.0) / 2.0).max(8.0),
            bounds.top() + METRICS.chrome.toolbar_height + 16.0,
        );
        self.editor_completion = None;
        self.clear_editor_hover();
        self.clear_asset_hover();
        self.command_palette.open();
        self.command_palette_edit_events.clear();
        let editor = if self.palette_source_focus(origin, context) {
            EditorContext::capture(self, context).map(Box::new)
        } else {
            None
        };
        let workspace = Box::new(palette_workspace::Origin::capture(self));
        self.open_app_popup(AppPopup::CommandPalette {
            anchor,
            editor,
            workspace,
        });
        self.command_palette_origin = Some(origin);
        context.request_repaint();
    }

    pub(super) fn dismiss_command_palette(&mut self, context: &egui::Context, restore: bool) {
        let origin = self.command_palette_origin.take();
        self.close_app_popup();
        if restore && let Some(origin) = origin {
            self.restore_palette_origin(context, origin);
        }
    }

    pub(super) fn restore_palette_origin_field(&self, context: &egui::Context, origin: Origin) {
        if origin.viewport == context.viewport_id()
            && let Some(focus) = origin.focus
        {
            context.memory_mut(|memory| memory.request_focus(focus));
        }
    }

    fn restore_palette_origin(&mut self, context: &egui::Context, origin: Origin) {
        self.restore_palette_origin_field(context, origin);
        crate::window_host::focus(
            context,
            origin.viewport,
            crate::window_host::FocusCause::ReturnFromChild,
        );
    }

    /// Admit before terminal/raw editor input, and keep all query keys in the
    /// child while open. Window-management commands still target its parent.
    pub(super) fn handle_palette_shortcuts(
        &mut self,
        context: &egui::Context,
        viewport: egui::ViewportId,
        shortcuts: &ShortcutBindings,
    ) -> bool {
        let toggle = context
            .input_mut_for(viewport, |input| {
                let index = input.events.iter().position(|event| {
                    let egui::Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        ..
                    } = event
                    else {
                        return false;
                    };
                    shortcuts.action_for_key_event(*key, *modifiers)
                        == Some(ShortcutAction::CommandPalette)
                })?;
                input.events.remove(index);
                Some(())
            })
            .is_some();
        if toggle {
            self.toggle_command_palette(context);
            return true;
        }
        if !self.command_palette_visible() {
            return false;
        }
        handle_window_management_shortcuts(context, viewport, shortcuts);
        if shortcuts
            .egui(ShortcutAction::CaptureUi)
            .is_some_and(|chord| {
                context.input_mut_for(viewport, |input| input.consume_shortcut(&chord))
            })
        {
            self.captures.queue_for_viewport(viewport);
        }
        true
    }

    pub(super) fn palette_native_command(
        &mut self,
        command: AppCommand,
        context: &egui::Context,
    ) -> bool {
        if !self.command_palette_visible() {
            return false;
        }
        let viewport = scoped_child_viewport_id(context, "tiptoptyp-popup-overlay");
        if matches!(command, AppCommand::CommandPalette | AppCommand::CloseTab) {
            self.dismiss_command_palette(context, true);
        } else {
            let event = match command {
                AppCommand::Cut => Some(egui::Event::Cut),
                AppCommand::Copy => Some(egui::Event::Copy),
                AppCommand::Paste => {
                    self.request_widget_paste(context, viewport);
                    None
                }
                _ => standard_text_edit_shortcut(command).map(|chord| egui::Event::Key {
                    key: chord.logical_key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: chord.modifiers,
                }),
            };
            if let Some(event) = event {
                self.command_palette_edit_events.push(event);
                context.request_repaint_of(viewport);
            }
        }
        true
    }

    pub(super) fn command_palette_entries(
        &self,
        context: &egui::Context,
    ) -> Vec<command_palette::Entry> {
        let origin = self
            .command_palette_origin
            .unwrap_or_else(|| self.palette_origin(context));
        let (editor, workspace) = match &self.app_popup {
            Some(AppPopup::CommandPalette {
                editor, workspace, ..
            }) => (
                editor.as_deref().filter(|editor| {
                    self.palette_source_owner_current(editor.tab, editor.document)
                }),
                Some(workspace.as_ref()),
            ),
            _ => (None, None),
        };
        let bindings = self.settings.effective_shortcuts();
        crate::native_menu::COMMAND_SPECS
            .iter()
            .filter(|spec| {
                spec.command != AppCommand::CommandPalette
                    && tex_refactor::Operation::for_file_command(spec.command).is_none()
            })
            .map(|spec| spec.shortcut_action)
            .chain(EXTRA.iter().copied())
            .map(|action| command_palette::Entry {
                action: command_palette::Command::Shortcut(action),
                label: if action == ShortcutAction::PreviewFitWidth {
                    "Fit preview to width"
                } else {
                    action.label()
                },
                category: action.group(),
                aliases: "",
                unavailable_reason: None,
                shortcut: bindings
                    .egui(action)
                    .map(|chord| context.format_shortcut(&chord)),
                enabled: self.palette_action_enabled(action, origin, context),
            })
            .chain(std::iter::once(command_palette::Entry {
                action: Command::Quit,
                label: "Quit tiptoptyp",
                category: "Application",
                aliases: "quit exit close all windows",
                unavailable_reason: None,
                shortcut: cfg!(target_os = "macos").then(|| {
                    context
                        .format_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, egui::Key::Q))
                }),
                enabled: !self.document_flow_busy() && !self.process_close_pending(),
            }))
            .chain(palette_workspace::Command::ALL.into_iter().map(|command| {
                let (_, label, aliases) = command.metadata();
                let unavailable_reason = match workspace {
                    Some(workspace) => workspace.unavailable(self, command),
                    None => Some("Open the palette from a workspace."),
                };
                command_palette::Entry {
                    action: Command::Workspace(command),
                    label,
                    category: "Workspace",
                    aliases,
                    unavailable_reason,
                    shortcut: None,
                    enabled: unavailable_reason.is_none(),
                }
            }))
            .chain(
                editor_commands().map(|(command, label, category, aliases)| {
                    let unavailable_reason = EditorContext::editor_unavailable(editor, command);
                    let shortcut = if let Command::TexRefactor(operation) = command {
                        operation
                            .file_command()
                            .and_then(|command| {
                                bindings.egui(command_spec(command).shortcut_action)
                            })
                            .map(|chord| context.format_shortcut(&chord))
                    } else {
                        None
                    };
                    command_palette::Entry {
                        action: command,
                        label,
                        category,
                        aliases,
                        unavailable_reason,
                        shortcut,
                        enabled: unavailable_reason.is_none(),
                    }
                }),
            )
            .chain(Rule::ALL.iter().copied().map(|rule| {
                let unavailable_reason = match editor {
                    Some(editor) => {
                        self.palette_autofix_unavailable(editor.tab, editor.document, rule)
                    }
                    None => Some("Focus the source of an editable TeX document."),
                };
                command_palette::Entry {
                    action: command_palette::Command::TexAutofix(rule),
                    label: rule.label(),
                    category: "TeX autofix",
                    aliases: rule.id(),
                    unavailable_reason,
                    shortcut: None,
                    enabled: unavailable_reason.is_none(),
                }
            }))
            .collect()
    }

    pub(super) fn palette_source_owner_current(&self, tab: u64, document: DocumentKey) -> bool {
        self.tabs.active_id() == Some(tab)
            && self.document().key() == document
            && !self.document_flow_busy()
            && !self.process_close_pending()
    }

    fn palette_autofix_unavailable(
        &self,
        tab: u64,
        document: DocumentKey,
        rule: Rule,
    ) -> Option<&'static str> {
        if !self.palette_source_owner_current(tab, document)
            || self.document().kind() != DocumentKind::Tex
            || self.source_edit_blocked()
        {
            Some("Focus the source of an editable TeX document.")
        } else if self.autofix.busy() {
            Some("Wait for the current autofix to finish.")
        } else if !rule.enabled(&self.settings.autofix) {
            Some("Enable this rule in Settings → Autofixing.")
        } else if rule.requires_badness() && !self.tex_tools.badness.is_available() {
            Some("This rule requires Badness.")
        } else {
            None
        }
    }

    pub(super) fn execute_palette_autofix(
        &mut self,
        tab: u64,
        document: DocumentKey,
        rule: Rule,
        context: &egui::Context,
    ) {
        if self
            .palette_autofix_unavailable(tab, document, rule)
            .is_none()
        {
            crate::window_host::return_focus(context);
            self.begin_autofix_rule(rule, context);
        }
    }

    fn palette_preview_target(&self, origin: Origin) -> Option<preview_controls::Target> {
        let target = origin
            .preview
            .or_else(|| self.main_preview_controls_target())
            .or_else(|| {
                self.preview_controls
                    .popout
                    .map(|_| self.preview_controls.popout_target)
            })?;
        match target {
            preview_controls::Target::Source if self.source_preview_available() => Some(target),
            preview_controls::Target::Asset(key)
                if self.pdfium_asset_requested() && key == self.document().key() =>
            {
                Some(target)
            }
            _ => None,
        }
    }

    fn palette_source_focus(&self, origin: Origin, context: &egui::Context) -> bool {
        !self.tabs.is_empty()
            && self.document().kind().is_editable()
            && !origin.terminal
            && origin.preview.is_none()
            && origin.viewport == context.viewport_id()
            && origin
                .focus
                .is_none_or(|id| id == source_editor_id(context))
    }

    fn palette_action_enabled(
        &self,
        action: ShortcutAction,
        origin: Origin,
        context: &egui::Context,
    ) -> bool {
        use ShortcutAction as A;
        if self.document_flow_busy() || self.process_close_pending() {
            return false;
        }
        let has_source = !self.tabs.is_empty() && self.document().kind().is_editable();
        let source_focus = self.palette_source_focus(origin, context);
        if let Some(spec) = crate::native_menu::COMMAND_SPECS
            .iter()
            .find(|spec| spec.shortcut_action == action)
        {
            return match action {
                A::Undo => {
                    source_focus
                        && !self.overleaf_source_locked()
                        && self.editor_history_availability(context).0
                }
                A::Redo => {
                    source_focus
                        && !self.overleaf_source_locked()
                        && self.editor_history_availability(context).1
                }
                A::ToggleComment | A::Format | A::TexQuickFix | A::NewTable | A::EditTable => {
                    source_focus && self.native_command_enabled(spec.command)
                }
                A::Cut | A::Paste if source_focus && self.overleaf_source_locked() => false,
                A::Cut | A::Copy | A::Paste | A::SelectAll => {
                    origin.terminal
                        || source_focus
                        || origin.viewport
                            == scoped_child_viewport_id(context, find_bar::VIEWPORT_SALT)
                        || origin.viewport
                            == scoped_child_viewport_id(context, preview_controls::SALT)
                        || origin.viewport
                            == crate::child_view::child_viewport_id(
                                scoped_child_viewport_id(context, "preview-window"),
                                preview_controls::SALT,
                            )
                        || (origin.viewport == context.viewport_id()
                            && origin.preview.is_none()
                            && origin.focus.is_some())
                }
                A::Find | A::FindReplace if origin.terminal => true,
                A::FindReplace if origin.preview.is_some() => false,
                _ => self.native_command_enabled(spec.command),
            };
        }
        match action {
            A::Compile => self.source_preview_available(),
            A::ToggleCompilation => {
                self.source_preview_available()
                    && compilation_pause_button_visible(
                        self.preview_language_support().build,
                        self.interactive_preview_requested(),
                    )
            }
            A::KeyboardShortcuts
            | A::RefreshWorkspace
            | A::ExplorerSearch
            | A::StatusHistory
            | A::UiScaleIn
            | A::UiScaleOut
            | A::UiScaleReset
            | A::Minimize
            | A::ToggleFullscreen
            | A::CloseWindow
            | A::CaptureUi
            | A::EditMenu
            | A::FileMenu
            | A::ViewMenu
            | A::WindowColor => true,
            A::Complete => source_focus && !self.source_edit_blocked(),
            A::CaretTooltip => source_focus,
            A::PointerTooltip => source_focus && context.pointer_latest_pos().is_some(),
            A::StageHunk | A::UnstageHunk | A::RevertHunk => {
                source_focus
                    && !self.git_hunk_job.is_running()
                    && (action != A::RevertHunk || !self.source_edit_blocked())
                    && self.git_hunk_at_caret(context).is_some()
            }
            A::NextTab | A::PreviousTab => self.tabs.len() > 1,
            A::ToggleTexMode => source_focus && !self.overleaf_source_locked() && origin.tex_mode,
            A::UseTabForPreview => {
                has_source && self.document().kind().typesetting_language().is_some()
            }
            A::ToggleFold | A::CollapseAll | A::ExpandAll => {
                source_focus
                    && self.document().kind().is_typst_or_tex()
                    && self.settings.line_numbers
            }
            A::FindNext | A::FindPrevious => source_focus || origin.terminal,
            A::ReplaceOne | A::ReplaceAll => source_focus && !self.overleaf_source_locked(),
            A::ToggleFindCase | A::ToggleFindRegex => source_focus,
            A::ToggleLineWrap | A::ToggleLineNumbers => has_source,
            A::ToggleStickyContext => has_source && self.document().kind().is_typst_or_tex(),
            A::PreviewZoomIn | A::PreviewZoomOut | A::PreviewZoomReset => {
                !self.tabs.is_empty() && self.preview_visible()
            }
            A::PreviewPreviousPage | A::PreviewNextPage | A::PreviewFitWidth => {
                self.preview_visible() && self.palette_preview_target(origin).is_some()
            }
            A::PreviousHunk | A::NextHunk => source_focus && !self.git_editor.hunks.is_empty(),
            _ => false,
        }
    }

    pub(super) fn execute_palette_action(
        &mut self,
        action: ShortcutAction,
        origin: Origin,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        if !self.palette_action_enabled(action, origin, context) {
            return;
        }
        let child = match action {
            ShortcutAction::LatexDiff => Some(latexdiff::SALT),
            ShortcutAction::TexDocumentation => Some(tex_documentation::SALT),
            ShortcutAction::ImportCitation => Some(citation::SALT),
            ShortcutAction::NewTable | ShortcutAction::EditTable => Some("tiptoptyp-table-editor"),
            ShortcutAction::NewFromTemplate => Some("tiptoptyp-templates"),
            _ => None,
        };
        if child.is_some() {
            // Preserve the source selection for the tool, but let its new child
            // activate. Returning native focus to the owner here races that
            // activation and leaves the modal's focused field without input.
            self.restore_palette_origin_field(context, origin);
        } else {
            self.restore_palette_origin(context, origin);
        }
        if let Some(target) = origin.preview
            && action == ShortcutAction::Find
        {
            self.preview_controls.select(target);
            self.preview_controls.open = true;
            self.preview_controls.focus_find = true;
            context.request_repaint();
            return;
        }
        // A View command must not be consumed by the text-field router's
        // suppression of source edits while Find or another field owns input.
        if action == ShortcutAction::ComfyPreview {
            self.execute_app_command(AppCommand::ComfyPreview, context, frame);
            return;
        }
        if let Some(spec) = crate::native_menu::COMMAND_SPECS
            .iter()
            .find(|spec| spec.shortcut_action == action)
        {
            if !self.route_edit_command_to_focused_widget(spec.command, context, origin.viewport) {
                self.execute_app_command(spec.command, context, frame);
            }
            if let Some(child) = child {
                let open = match child {
                    "tiptoptyp-table-editor" => self.table_editor.is_some(),
                    "tiptoptyp-templates" => self.template_picker.is_some(),
                    _ => self.tool_dialog_salt() == Some(child),
                };
                if open {
                    ChildViewHost::request_focus_on_show(context, child);
                } else {
                    // A refused command (for example New Table inside math)
                    // has no child to receive input; return to its source.
                    self.restore_palette_origin(context, origin);
                }
            }
            return;
        }
        use ShortcutAction as A;
        match action {
            A::Compile => self.compile_pdf(frame),
            A::ToggleCompilation => self.toggle_compilation_paused(),
            A::NextTab | A::PreviousTab => {
                let active = self.tabs.active_index().unwrap();
                let count = self.tabs.len();
                let index = if action == A::PreviousTab {
                    (active + count - 1) % count
                } else {
                    (active + 1) % count
                };
                self.activate_tab(self.tabs.id_at(index).unwrap(), context);
            }
            A::UiScaleIn => self.adjust_ui_scale(5, context),
            A::UiScaleOut => self.adjust_ui_scale(-5, context),
            A::PreviewZoomIn | A::PreviewZoomOut | A::PreviewZoomReset => {
                let zoom = match action {
                    A::PreviewZoomIn => PreviewZoomAction::In,
                    A::PreviewZoomOut => PreviewZoomAction::Out,
                    _ => PreviewZoomAction::Reset,
                };
                if let Some(target) = origin.preview {
                    self.preview_control_action_for(
                        target,
                        match zoom {
                            PreviewZoomAction::In => preview_controls::Action::ZoomIn,
                            PreviewZoomAction::Out => preview_controls::Action::ZoomOut,
                            PreviewZoomAction::Reset => preview_controls::Action::Fit,
                        },
                    );
                } else if !self.route_preview_zoom(context, zoom) {
                    let preview = if self.document().kind().preview_only() {
                        &mut self.asset_preview
                    } else {
                        &mut self.preview
                    };
                    image_view::request_zoom(preview, zoom);
                }
            }
            A::PreviewPreviousPage | A::PreviewNextPage | A::PreviewFitWidth => {
                let Some(target) = self.palette_preview_target(origin) else {
                    return;
                };
                let snapshot = match target {
                    preview_controls::Target::Source if self.interactive_preview_active() => {
                        self.preview_controls.web.clone()
                    }
                    preview_controls::Target::Source => self.pdfium_preview.controls_snapshot(),
                    preview_controls::Target::Asset(_) => self.pdfium_asset.controls_snapshot(),
                };
                if let Some(action) = preview_page_action(action, &snapshot) {
                    self.preview_control_action_for(target, action);
                }
            }
            A::PreviousHunk | A::NextHunk => {
                if self.document_diff.is_some() {
                    self.navigate_document_diff(context, action == A::PreviousHunk);
                } else {
                    self.navigate_hunk(
                        context,
                        action == A::PreviousHunk,
                        git_actions::HunkNavigation::Editor,
                    );
                }
            }
            A::CaptureUi => {
                self.captures.queue_for_viewport(origin.viewport);
            }
            A::CloseWindow => {
                let target = crate::window_host::management_target(context, origin.viewport);
                if target == context.viewport_id() && self.is_dirty_for_close() {
                    self.request_document_replacement(
                        DeferredDocumentAction::CloseWindow,
                        "closing this window",
                    );
                } else {
                    context.send_viewport_cmd_to(target, egui::ViewportCommand::Close);
                }
            }
            A::Complete => self.request_completions_at_caret(context),
            A::CaretTooltip | A::PointerTooltip => self.toggle_keyboard_tooltip(action, context),
            A::StageHunk | A::UnstageHunk | A::RevertHunk => {
                use crate::git::repository::hunks::Action as HunkAction;
                if let Some(chunk) = self.git_hunk_at_caret(context)
                    && let Some(action) = HunkAction::ALL
                        .into_iter()
                        .find(|hunk| hunk.shortcut() == action)
                {
                    self.perform_hunk_action(context, action, self.document().key(), chunk);
                }
            }
            A::Minimize => context.send_viewport_cmd_to(
                crate::window_host::management_target(context, origin.viewport),
                egui::ViewportCommand::Minimized(true),
            ),
            A::ToggleFullscreen => {
                let target = crate::window_host::management_target(context, origin.viewport);
                let fullscreen = context
                    .input_for(target, |input| input.viewport().fullscreen)
                    .unwrap_or(false);
                context
                    .send_viewport_cmd_to(target, egui::ViewportCommand::Fullscreen(!fullscreen));
            }
            _ => self.execute_extra_shortcut(action, context),
        }
        context.request_repaint();
    }
}

fn preview_page_action(
    action: ShortcutAction,
    snapshot: &preview_controls::Snapshot,
) -> Option<preview_controls::Action> {
    use preview_controls::Action;
    match action {
        ShortcutAction::PreviewPreviousPage => Some(Action::Page(snapshot.page.saturating_sub(1))),
        ShortcutAction::PreviewNextPage => Some(Action::Page(
            snapshot
                .page
                .saturating_add(1)
                .min(snapshot.count.saturating_sub(1)),
        )),
        ShortcutAction::PreviewFitWidth => Some(Action::Fit),
        _ => None,
    }
}

#[cfg(test)]
#[path = "palette_actions_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "palette_target_tests.rs"]
mod target_tests;
