//! Local TeX transformations own one source revision from menu to acceptance.
use super::*;
use crate::git::editor::{document_diff::DocumentDiff, full_view};
use crate::tex::refactor::{InlineScope, Plan, inputs};

pub(super) mod rename;

pub(super) const SALT: &str = "tiptoptyp-tex-refactor";
const EXTRACTION_NAME: &str = "newmacro";
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Operation {
    Inline,
    InlineAll,
    Extract,
    ToggleArrow,
    UnusedLabels,
    UnnumberUnused,
    AddLabel,
    AddLabels,
    ConvertReference,
    RenameLabel,
    RenameCitation,
    SizeBrackets,
}
impl Operation {
    const FILE_COMMANDS: [(AppCommand, Self); 3] = [
        (AppCommand::CommentUnusedTexLabels, Self::UnusedLabels),
        (AppCommand::UnnumberUnusedTexEquations, Self::UnnumberUnused),
        (AppCommand::AddMissingTexLabels, Self::AddLabels),
    ];

    pub(super) fn file_command(self) -> Option<AppCommand> {
        Self::FILE_COMMANDS
            .iter()
            .find_map(|&(command, operation)| (operation == self).then_some(command))
    }

    pub(super) fn for_file_command(command: AppCommand) -> Option<Self> {
        Self::FILE_COMMANDS
            .iter()
            .find_map(|&(candidate, operation)| (candidate == command).then_some(operation))
    }

    pub(super) const ALL: [Self; 12] = [
        Self::Inline,
        Self::InlineAll,
        Self::Extract,
        Self::ToggleArrow,
        Self::UnusedLabels,
        Self::UnnumberUnused,
        Self::AddLabel,
        Self::AddLabels,
        Self::ConvertReference,
        Self::RenameLabel,
        Self::RenameCitation,
        Self::SizeBrackets,
    ];
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Inline => "Inline command…",
            Self::InlineAll => "Inline all uses in this file…",
            Self::Extract => "Define command from selection…",
            Self::ToggleArrow => "Toggle arrow notation…",
            Self::SizeBrackets => "Convert brackets…",
            Self::UnusedLabels => "Comment out unused labels…",
            Self::UnnumberUnused => "Unnumber unused equations…",
            Self::AddLabel => "Add label at cursor…",
            Self::AddLabels => "Add missing labels in this file…",
            Self::ConvertReference => "Convert numbered reference…",
            Self::RenameLabel => "Rename LaTeX label…",
            Self::RenameCitation => "Rename citation key…",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Inline => "Inline command",
            Self::InlineAll => "Inline all uses",
            Self::Extract => "Define command",
            Self::ToggleArrow => "Toggle arrow notation",
            Self::SizeBrackets => "Convert brackets",
            Self::UnusedLabels => "Comment out unused labels",
            Self::UnnumberUnused => "Unnumber equations with unused labels",
            Self::AddLabel => "Add label",
            Self::AddLabels => "Add missing labels",
            Self::ConvertReference => "Convert numbered reference",
            Self::RenameLabel => rename::Kind::Label.title(),
            Self::RenameCitation => rename::Kind::Citation.title(),
        }
    }
    pub(super) const fn target(self) -> &'static str {
        match self {
            Self::Inline => "tex_refactor.inline",
            Self::InlineAll => "tex_refactor.inline_all",
            Self::Extract => "tex_refactor.extract",
            Self::ToggleArrow => "tex_refactor.arrow",
            Self::SizeBrackets => "tex_refactor.brackets",
            Self::UnusedLabels => "tex_refactor.labels",
            Self::UnnumberUnused => "tex_refactor.unnumber",
            Self::AddLabel => "tex_refactor.add_label",
            Self::AddLabels => "tex_refactor.add_labels",
            Self::ConvertReference => "tex_refactor.convert_reference",
            Self::RenameLabel => "tex_refactor.rename_label",
            Self::RenameCitation => "tex_refactor.rename_citation",
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct Target {
    tab: u64,
    kind: DocumentKind,
    snapshot: crate::document::DocumentSnapshot,
    caret_character: usize,
    selection_characters: Range<usize>,
    cursor: CCursorRange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct MenuTarget {
    pub(super) target: Target,
    pub(super) actions: Vec<Operation>,
}

impl MenuTarget {
    pub(super) fn capture(app: &EditorApp, target: Target) -> Option<Box<Self>> {
        let mut actions = app.tex_refactor_actions(&target);
        actions.retain(|operation| operation.file_command().is_none());
        (!actions.is_empty()).then(|| Box::new(Self { target, actions }))
    }
}
impl PartialEq for Target {
    fn eq(&self, other: &Self) -> bool {
        self.tab == other.tab
            && self.snapshot.key() == other.snapshot.key()
            && self.caret_character == other.caret_character
            && self.selection_characters == other.selection_characters
            && self.cursor == other.cursor
    }
}
impl Eq for Target {}
impl Target {
    pub(super) fn capture(
        app: &EditorApp,
        location: preview_jump::SourceLocation,
        selection: Option<&liquid::BoundSelection>,
    ) -> Option<Self> {
        if location.key != app.document().key() {
            return None;
        }
        let cursor = selection
            .and_then(|selection| selection.selection_cursor(location.key))
            .unwrap_or_else(|| CCursorRange::one(CCursor::new(location.char_index)));
        Self::at_cursor(app, location.char_index, cursor)
    }
    fn at_cursor(app: &EditorApp, caret_character: usize, cursor: CCursorRange) -> Option<Self> {
        if (app.document().kind() != DocumentKind::Tex && !app.is_bibliography())
            || app.source_edit_blocked()
        {
            return None;
        }
        let selected = cursor.as_sorted_char_range();
        Some(Self {
            tab: app.tabs.active_id()?,
            kind: app.document().kind(),
            snapshot: app.document().snapshot(),
            caret_character,
            selection_characters: selected.start.0..selected.end.0,
            cursor,
        })
    }
    pub(super) fn has_selection(&self) -> bool {
        !self.selection_characters.is_empty()
    }
    fn macro_source<'a>(&'a self, app: &EditorApp) -> inputs::Source<'a> {
        inputs::Source::new(
            self.snapshot.source(),
            app.document().path().as_deref(),
            &app.project_index,
        )
    }
    fn caret_byte(&self) -> Result<usize, String> {
        byte_offset(self.snapshot.source(), self.caret_character)
            .ok_or_else(|| "The source position changed. Reopen the menu.".into())
    }
    pub(super) fn bracket_pair(&self) -> Option<crate::delimiters::sizing::Pair> {
        crate::delimiters::sizing::Pair::at(self.snapshot.source(), self.caret_byte().ok()?)
    }

    fn selection_bytes(&self) -> Result<Range<usize>, String> {
        let source = self.snapshot.source();
        let start = byte_offset(source, self.selection_characters.start);
        let end = byte_offset(source, self.selection_characters.end);
        match (start, end) {
            (Some(start), Some(end)) => Ok(start..end),
            _ => Err("The selection changed. Select the expression again.".into()),
        }
    }
    fn current(&self, app: &EditorApp) -> bool {
        app.tabs.active_id() == Some(self.tab)
            && !app.tabs.is_empty()
            && app.document().key() == self.snapshot.key()
            && app.document().kind() == self.kind
    }

    fn rename_symbol(&self) -> Option<rename::Symbol> {
        rename::symbol_at(
            self.snapshot.source(),
            self.caret_byte().ok()?,
            self.kind != DocumentKind::Tex,
        )
    }
}

fn byte_offset(source: &str, character: usize) -> Option<usize> {
    source
        .char_indices()
        .map(|(byte, _)| byte)
        .chain(std::iter::once(source.len()))
        .nth(character)
}

#[derive(Default)]
pub(super) enum State {
    #[default]
    Closed,
    Naming(Draft),
    ScanningRename(Box<rename::Scanning>),
    Reviewing(Review),
    ReviewingRename(Box<rename::Review>),
    Rejected {
        target: Target,
        message: String,
    },
    Stale,
}
#[derive(Clone)]
pub(super) struct Draft {
    target: Target,
    declaration: String,
    rename: Option<rename::Symbol>,
    error: Option<String>,
    initial_name: Option<Range<usize>>,
    edit_events: Vec<egui::Event>,
}
pub(super) struct Review {
    target: Target,
    plan: Plan,
    /// Display context only; Target and Plan retain both full source documents.
    diff: DocumentDiff,
    presentation: Presentation,
    project_operation: Option<Operation>,
    dependencies: inputs::Dependencies,
}

enum Presentation {
    AwaitingFirstPaint,
    Presented,
}

impl Review {
    fn present(&mut self, ui: &egui::Ui, id: egui::Id) {
        if matches!(self.presentation, Presentation::AwaitingFirstPaint) {
            full_view::reset_comparison_scroll(ui, id);
            self.presentation = Presentation::Presented;
        }
    }
}

/// Keep the first changed alignment row visible when opening a late-file edit.
/// Retain every changed row and everything between the first and last change;
/// only outside unchanged lines can be omitted. This runs once per proposal.
fn review_diff(before: &str, after: &str) -> DocumentDiff {
    let pairs = crate::git::line_diff::align_lines(before, after);
    let Some(first) = pairs.iter().position(|pair| pair.changed) else {
        return DocumentDiff::new(before.into(), after);
    };
    let last = pairs
        .iter()
        .rposition(|pair| pair.changed)
        .expect("a first change has a last change");
    let start = first.saturating_sub(3);
    let end = last.saturating_add(4).min(pairs.len());
    let before_lines: Vec<_> = before.split_inclusive('\n').collect();
    let after_lines: Vec<_> = after.split_inclusive('\n').collect();
    let mut old = String::new();
    let mut new = String::new();
    for pair in &pairs[start..end] {
        if let Some(line) = pair.old {
            old.push_str(before_lines[line]);
        }
        if let Some(line) = pair.new {
            new.push_str(after_lines[line]);
        }
    }
    DocumentDiff::new(old, &new)
}

impl State {
    pub(super) fn visible(&self) -> bool {
        !matches!(self, Self::Closed)
    }
    fn owner(&self) -> Option<&Target> {
        match self {
            Self::Naming(draft) => Some(&draft.target),
            Self::ScanningRename(scan) => Some(&scan.draft.target),
            Self::Reviewing(review) => Some(&review.target),
            Self::ReviewingRename(review) => Some(&review.target),
            Self::Rejected { target, .. } => Some(target),
            Self::Closed | Self::Stale => None,
        }
    }
    fn macro_review(
        target: Target,
        plan: Result<Plan, String>,
        dependencies: inputs::Dependencies,
    ) -> Self {
        let mut state = Self::review(target, plan);
        if let Self::Reviewing(review) = &mut state {
            review.dependencies = dependencies;
        }
        state
    }

    fn review(target: Target, result: Result<Plan, String>) -> Self {
        match result {
            Ok(plan) => {
                let diff = review_diff(target.snapshot.source(), plan.preview());
                Self::Reviewing(Review {
                    target,
                    plan,
                    diff,
                    presentation: Presentation::AwaitingFirstPaint,
                    project_operation: None,
                    dependencies: Default::default(),
                })
            }
            Err(message) => Self::Rejected { target, message },
        }
    }
    #[cfg(any(test, all(feature = "desktop-ui-tests", target_os = "macos")))]
    fn phase(&self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Naming(_) => "naming",
            Self::ScanningRename(_) => "scanning",
            Self::Reviewing(_) | Self::ReviewingRename(_) => "reviewing",
            Self::Rejected { .. } => "rejected",
            Self::Stale => "stale",
        }
    }
}

impl EditorApp {
    pub(super) fn tex_file_refactor_available(&self) -> bool {
        self.document().kind() == DocumentKind::Tex
            && !self.tabs.is_empty()
            && !self.source_edit_blocked()
            && !self.document_flow_busy()
            && !self.process_close_pending()
    }

    pub(super) fn tex_file_refactor_target(&self, context: &egui::Context) -> Option<Target> {
        self.tex_refactor_target_at_cursor(context)
            .or_else(|| Target::at_cursor(self, 0, CCursorRange::default()))
    }

    pub(super) fn begin_tex_file_refactor(
        &mut self,
        operation: Operation,
        context: &egui::Context,
    ) {
        if let Some(target) = self.tex_file_refactor_target(context) {
            self.begin_tex_refactor(target, operation, context);
        }
    }

    pub(super) fn tex_refactor_target_at_cursor(&self, context: &egui::Context) -> Option<Target> {
        let cursor = egui::text_edit::TextEditState::load(context, source_editor_id(context))?
            .cursor
            .char_range()?;
        Target::at_cursor(self, cursor.primary.index.0, cursor)
    }

    pub(super) fn tex_refactor_actions(&self, target: &Target) -> Vec<Operation> {
        use crate::tex::refactor::{self, labels, math};
        if !target.current(self) || self.source_edit_blocked() || self.document_flow_busy() {
            return Vec::new();
        }
        let rename = target.rename_symbol().map(|symbol| symbol.kind);
        if target.kind != DocumentKind::Tex {
            return (rename == Some(rename::Kind::Citation))
                .then_some(Operation::RenameCitation)
                .into_iter()
                .collect();
        }
        let Ok(caret) = target.caret_byte() else {
            return Vec::new();
        };
        let source = target.snapshot.source();
        let macros = target.macro_source(self);
        let (inline, inline_all) = macros.offset(caret).map_or((false, false), |at| {
            refactor::inline_actions(&macros.text, at)
        });
        let (label_here, labels_in_file) = self
            .label_context()
            .ok()
            .filter(|(covers, compiled)| {
                !covers || self.project_index.warning().is_none() || compiled.is_some()
            })
            .map_or((false, false), |_| labels::missing_labels(source, caret));

        Operation::ALL
            .into_iter()
            .filter(|operation| match operation {
                Operation::Inline => inline,
                Operation::InlineAll => inline_all,
                Operation::Extract => {
                    target.has_selection()
                        && target
                            .selection_bytes()
                            .and_then(|bytes| macros.selection(bytes))
                            .is_ok_and(|range| refactor::can_extract(&macros.text, range))
                }
                Operation::ToggleArrow => {
                    (source.contains(r"\to") || source.contains(r"\xrightarrow"))
                        && math::arrow(source, caret).is_ok()
                }
                Operation::UnusedLabels => {
                    source.contains(r"\label") && self.unused_label_plan(source, false).is_ok()
                }
                Operation::UnnumberUnused => {
                    source.contains(r"\label") && self.unused_label_plan(source, true).is_ok()
                }
                Operation::SizeBrackets => target.bracket_pair().is_some(),
                Operation::AddLabel => label_here,
                Operation::AddLabels => labels_in_file,
                Operation::ConvertReference => self.project_refactoring(target, *operation).is_ok(),
                Operation::RenameLabel => rename == Some(rename::Kind::Label),
                Operation::RenameCitation => rename == Some(rename::Kind::Citation),
            })
            .collect()
    }

    pub(super) fn begin_tex_refactor(
        &mut self,
        target: Target,
        operation: Operation,
        context: &egui::Context,
    ) {
        if !target.current(self) || self.source_edit_blocked() || self.document_flow_busy() {
            return;
        }
        if target.kind != DocumentKind::Tex && operation != Operation::RenameCitation {
            return;
        }
        self.auto_pair_input.cancel();
        self.close_app_popup();
        self.clear_editor_hover();
        self.clear_asset_hover();
        self.find_bar.close();
        ChildViewHost::close(context, find_bar::VIEWPORT_SALT);
        self.tex_refactor = match operation {
            Operation::SizeBrackets => {
                if let Some(pair) = target.bracket_pair() {
                    self.open_bracket_sizes(context, pair);
                }
                return;
            }
            Operation::RenameLabel | Operation::RenameCitation => {
                let kind = if operation == Operation::RenameLabel {
                    rename::Kind::Label
                } else {
                    rename::Kind::Citation
                };
                match target.rename_symbol().filter(|symbol| symbol.kind == kind) {
                    Some(symbol) => State::Naming(Draft {
                        target,
                        initial_name: Some(0..symbol.key.chars().count()),
                        declaration: symbol.key.clone(),
                        rename: Some(symbol),
                        error: None,
                        edit_events: Vec::new(),
                    }),
                    None => State::Rejected {
                        target,
                        message: "Place the cursor on a literal TeX reference key.".into(),
                    },
                }
            }
            Operation::Extract => {
                let result = target.selection_bytes().and_then(|selection| {
                    let macros = target.macro_source(self);
                    crate::tex::refactor::draft_declaration(
                        &macros.text,
                        macros.selection(selection)?,
                        EXTRACTION_NAME,
                    )
                });
                match result {
                    Ok(declaration) => {
                        let start = declaration
                            .find(EXTRACTION_NAME)
                            .expect("fresh command name");
                        State::Naming(Draft {
                            target,
                            declaration,
                            rename: None,
                            error: None,
                            edit_events: Vec::new(),
                            initial_name: Some(start..start + EXTRACTION_NAME.len()),
                        })
                    }
                    Err(message) => State::Rejected { target, message },
                }
            }
            Operation::Inline | Operation::InlineAll => {
                let scope = if operation == Operation::InlineAll {
                    InlineScope::AllOccurrences
                } else {
                    InlineScope::Occurrence
                };
                let macros = target.macro_source(self);
                let result = target.caret_byte().and_then(|caret| {
                    let at = macros
                        .offset(caret)
                        .ok_or("Select a use after the preamble.")?;
                    macros.local(crate::tex::refactor::inline(&macros.text, at, scope)?)
                });
                let dependencies = macros.dependencies;
                State::macro_review(target, result, dependencies)
            }
            Operation::ToggleArrow => {
                let result = target.caret_byte().and_then(|caret| {
                    crate::tex::refactor::math::arrow(target.snapshot.source(), caret)
                });
                State::review(target, result)
            }
            Operation::UnusedLabels
            | Operation::UnnumberUnused
            | Operation::AddLabel
            | Operation::AddLabels
            | Operation::ConvertReference => {
                let result = self.project_refactoring(&target, operation);
                let mut state = State::review(target, result);
                if let State::Reviewing(review) = &mut state {
                    review.project_operation = Some(operation);
                }
                state
            }
        };
        if let State::Rejected { message, .. } = &self.tex_refactor {
            self.report_action(NoticeKind::Error, message.clone());
        }
        context.request_repaint();
    }

    fn project_refactoring(&self, target: &Target, operation: Operation) -> Result<Plan, String> {
        let source = target.snapshot.source();
        if matches!(
            operation,
            Operation::UnusedLabels | Operation::UnnumberUnused
        ) {
            return self.unused_label_plan(source, operation == Operation::UnnumberUnused);
        }
        let (preview_covers_document, compiled) = self.label_context()?;
        let labels = &self.settings.tex_label_prefixes;
        if operation == Operation::ConvertReference {
            let compiled = compiled.ok_or("Compile the TeX project to resolve label numbers.")?;
            return crate::tex::refactor::labels::convert_reference(
                source,
                target.caret_byte()?,
                labels,
                &self.project_index,
                compiled,
            );
        }
        if preview_covers_document && self.project_index.warning().is_some() && compiled.is_none() {
            return Err(
                "Compile the TeX project to check for duplicate labels in its included files."
                    .into(),
            );
        }
        let caret = (operation == Operation::AddLabel)
            .then(|| target.caret_byte())
            .transpose()?;
        let empty = ProjectIndex::default();
        let project = if preview_covers_document {
            &self.project_index
        } else {
            &empty
        };
        crate::tex::refactor::labels::add(source, caret, labels, project, compiled)
    }

    fn label_context(&self) -> Result<(bool, Option<&crate::tex::labels::CompiledLabels>), String> {
        if self.project_index_deadline.is_pending() || self.project_index_job.is_running() {
            return Err("Wait for the project index to finish, then reopen this action.".into());
        }
        let preview_covers_document = self.current_is_preview_document()
            || self.document().path().as_ref().is_some_and(|path| {
                self.project_index.subfiles.contains(path)
                    || self
                        .current_tex_build()
                        .is_some_and(|build| build.entry == *path)
            });
        let compiled = (preview_covers_document
            && self.preview_document_kind() == DocumentKind::Tex
            && matches!(self.preview.status, PreviewStatus::Ready(_))
            && self
                .preview
                .content
                .artifact_key()
                .is_some_and(|key| key.revision == self.preview_document_revision())
            && self.tex_dependencies_current())
        .then(|| self.preview.compiled_tex_labels())
        .flatten();
        Ok((preview_covers_document, compiled))
    }

    fn unused_label_plan(&self, source: &str, unnumber: bool) -> Result<Plan, String> {
        if self.project_index_deadline.is_pending() || self.project_index_job.is_running() {
            return Err("Wait for the project index to finish, then reopen this action.".into());
        }
        if self.activity.index_error.is_some()
            || self.project_index.warning().is_some()
            || !self
                .project_index
                .tags
                .iter()
                .any(|tag| Some(&tag.path) == self.document().path().as_ref())
        {
            return Err("Preview a project entry that includes this file and has a complete reference index.".into());
        }
        let references = self
            .project_index
            .references
            .iter()
            .map(|entry| entry.label.as_str())
            .collect();
        crate::tex::refactor::math::unused_labels(source, &references, unnumber)
    }

    pub(super) fn update_tex_refactor(&mut self) -> bool {
        if self
            .tex_refactor
            .owner()
            .is_some_and(|owner| !owner.current(self))
        {
            self.tex_refactor = State::Stale;
            return true;
        }
        let State::ScanningRename(scan) = &mut self.tex_refactor else {
            return false;
        };
        match scan.poll() {
            crate::worker::LatestJobPoll::Ready(proposal) => {
                let target = scan.draft.target.clone();
                self.tex_refactor =
                    State::ReviewingRename(Box::new(rename::Review::new(target, proposal)));
            }
            crate::worker::LatestJobPoll::Failed(error) => {
                let mut draft = scan.draft.clone();
                draft.error = Some(error);
                self.tex_refactor = State::Naming(draft);
            }
            crate::worker::LatestJobPoll::Idle | crate::worker::LatestJobPoll::Pending => {
                return false;
            }
        }
        true
    }

    pub(super) fn close_tex_refactor(&mut self, context: &egui::Context) {
        self.tex_refactor = State::Closed;
        self.retire_tex_refactor_paste(context);
        ChildViewHost::close(context, SALT);
        crate::window_host::return_focus(context);
    }

    fn retire_tex_refactor_paste(&mut self, context: &egui::Context) {
        let child = scoped_child_viewport_id(context, SALT);
        if self
            .pending_widget_paste
            .is_some_and(|paste| paste.viewport == child)
        {
            self.pending_widget_paste = None;
        }
    }

    pub(super) fn route_tex_refactor_edit_command(
        &mut self,
        command: AppCommand,
        context: &egui::Context,
        viewport: egui::ViewportId,
    ) {
        if viewport != scoped_child_viewport_id(context, SALT) {
            return;
        }
        let State::Naming(draft) = &mut self.tex_refactor else {
            return;
        };
        let event = match command {
            AppCommand::Paste => {
                self.request_widget_paste(context, viewport);
                return;
            }
            AppCommand::Cut => egui::Event::Cut,
            AppCommand::Copy => egui::Event::Copy,
            _ => {
                let Some(shortcut) = standard_text_edit_shortcut(command) else {
                    return;
                };
                egui::Event::Key {
                    key: shortcut.logical_key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: shortcut.modifiers,
                }
            }
        };
        draft.edit_events.push(event);
        context.request_repaint_of(viewport);
    }

    fn preview_tex_refactor(&mut self, context: &egui::Context) {
        if !matches!(self.tex_refactor, State::Naming(_)) {
            return;
        }
        let State::Naming(mut draft) = std::mem::take(&mut self.tex_refactor) else {
            return;
        };
        if !draft.target.current(self) || self.source_edit_blocked() {
            self.tex_refactor = State::Stale;
            return;
        }
        if let Some(symbol) = draft.rename.clone() {
            self.tex_refactor = match rename::Scanning::start(self, draft, symbol, context) {
                Ok(scanning) => State::ScanningRename(Box::new(scanning)),
                Err(error) => {
                    let (mut draft, error) = *error;
                    draft.error = Some(error);
                    State::Naming(draft)
                }
            };
            return;
        }
        let macros = draft.target.macro_source(self);
        let result = draft.target.selection_bytes().and_then(|selection| {
            macros.local(crate::tex::refactor::extract(
                &macros.text,
                macros.selection(selection)?,
                &draft.declaration,
            )?)
        });
        let dependencies = macros.dependencies;
        match result {
            Ok(plan) => {
                self.tex_refactor = State::macro_review(draft.target, Ok(plan), dependencies)
            }
            Err(error) => {
                draft.error = Some(error);
                self.tex_refactor = State::Naming(draft);
            }
        }
    }

    fn accept_tex_refactor(&mut self) -> Result<(), String> {
        if !matches!(self.tex_refactor, State::Reviewing(_)) {
            return Ok(());
        }
        let State::Reviewing(review) = std::mem::take(&mut self.tex_refactor) else {
            return Ok(());
        };
        if !review.target.current(self) || self.source_edit_blocked() {
            self.tex_refactor = State::Stale;
            return Err("The document changed. Request the refactoring again.".into());
        }
        // Recheck only the small declaration files actually used for this
        // proposal. Menu/paint paths never read from disk.
        if !review.dependencies.current(|path, expected| {
            if let Some(tab) = self.source_tab_for_path(path) {
                return self
                    .document_for_tab(tab)
                    .is_some_and(|d| d.source() == expected);
            }
            path.starts_with(&self.workspace_root)
                && path.canonicalize().is_ok_and(|p| p == path)
                && fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == expected.len() as u64)
                && fs::read_to_string(path).is_ok_and(|s| s == expected)
        }) {
            self.tex_refactor = State::Stale;
            return Err("A macro definition file changed. Request the refactoring again.".into());
        }
        if let Some(operation) = review.project_operation
            && !self
                .project_refactoring(&review.target, operation)
                .is_ok_and(|fresh| fresh.preview() == review.plan.preview())
        {
            self.tex_refactor = State::Stale;
            return Err("Project references changed. Request the refactoring again.".into());
        }
        let applied = match review.plan.apply(self.document().source()) {
            Ok(applied) => applied,
            Err(message) => {
                self.tex_refactor = State::Rejected {
                    target: review.target,
                    message: message.clone(),
                };
                return Err(message);
            }
        };
        let Some(selected) = applied.source.get(applied.selection.clone()) else {
            self.tex_refactor = State::Rejected {
                target: review.target,
                message: "The proposed selection is invalid.".into(),
            };
            return Err("The proposed selection is invalid.".into());
        };
        let start = applied.source[..applied.selection.start].chars().count();
        let end = start + selected.chars().count();
        self.document_mut()
            .edit(review.target.cursor, |source| *source = applied.source);
        self.pending_editor_selection = Some(EditorSelection::Focus(start..end));
        self.find_bar.search.clear();
        self.mark_edited();
        let occurrences = count_label(review.plan.occurrences(), "occurrence", "occurrences");
        self.report_action(
            NoticeKind::Success,
            format!("Applied {} · {occurrences}", review.plan.label()),
        );
        Ok(())
    }

    fn accept_reference_rename(&mut self, context: &egui::Context) -> Result<(), String> {
        let State::ReviewingRename(review) = std::mem::take(&mut self.tex_refactor) else {
            unreachable!("a rename review owns its acceptance");
        };
        let result = if !review.target.current(self)
            || self.source_edit_blocked()
            || self.local_save.is_running()
        {
            Err(
                "The document changed or a file save is in progress. Reopen the rename action."
                    .into(),
            )
        } else {
            review.proposal.validate(self)
        };
        if let Err(message) = result {
            self.tex_refactor = State::Rejected {
                target: review.target,
                message: message.clone(),
            };
            self.report_action(NoticeKind::Error, message.clone());
            return Err(message);
        }
        let count = review.proposal.changes.len();
        let new_key = review.proposal.new_key;
        self.apply_reviewed_source_changes(review.proposal.changes, context);
        let files = count_label(count, "file", "files");
        self.report_action(
            NoticeKind::Success,
            format!("Renamed to {new_key} in {files}"),
        );
        Ok(())
    }

    pub(super) fn show_tex_refactor(&mut self, context: &egui::Context) {
        if !self.tex_refactor.visible() {
            return;
        }
        let Some(owner) = context.input(|input| input.viewport().inner_rect) else {
            return;
        };
        let style = context.style_of(context.theme());
        let parent = context.viewport_id();
        let child = scoped_child_viewport_id(context, SALT);
        self.show_owned_child(
            context,
            ChildViewSpec::modal(SALT, "TeX refactoring", owner, "tex-refactor"),
            context.theme(),
            &style,
            move |app, ui, input| {
                if !app.tex_refactor.visible() {
                    return;
                }
                let pending_paste = app
                    .pending_widget_paste
                    .filter(|pending| pending.viewport == child);
                let admit_paste = pending_paste.is_some_and(|pending| {
                    pending.admits(child, ui.ctx().cumulative_frame_nr_for(parent))
                });
                let shortcuts = app.settings.effective_shortcuts();
                let mut paste_requested = false;
                let mut paste_admitted = false;
                let mut action = None;
                handle_window_management_shortcuts(ui.ctx(), ui.ctx().viewport_id(), &shortcuts);
                let naming = matches!(&app.tex_refactor, State::Naming(_));
                let allow_accept = naming
                    || (matches!(
                        app.tex_refactor,
                        State::Reviewing(_) | State::ReviewingRename(_)
                    ) && !crate::shortcuts::focused_widget_owns_dialog_return(
                        ui.ctx(),
                        &shortcuts,
                    ));
                let shortcut = ui.input_mut(|input| {
                    crate::shortcuts::consume_dialog_action(input, &shortcuts, |action| {
                        action == ShortcutAction::CancelDialog || allow_accept
                    })
                });
                if input.close_requested
                    || shortcut == Some(ShortcutAction::CancelDialog)
                    || [ShortcutAction::CloseWindow, ShortcutAction::CloseTab]
                        .into_iter()
                        .any(|key| {
                            shortcuts.binding(key).is_some_and(|key| {
                                ui.input_mut(|input| input.consume_shortcut(&key.egui()))
                            })
                        })
                {
                    action = Some(merge_action(action, Action::Cancel));
                } else if shortcut == Some(ShortcutAction::AcceptDialog) {
                    action = Some(merge_action(
                        action,
                        if naming {
                            Action::Preview
                        } else {
                            Action::Accept
                        },
                    ));
                }
                ui.painter()
                    .rect_filled(ui.max_rect(), 0.0, Color32::from_black_alpha(64));
                let _editing = if let State::Naming(draft) = &mut app.tex_refactor {
                    let edits = prepare_child_widget_edit_events(ui.ctx(), &shortcuts, admit_paste);
                    paste_requested |= edits.paste_requested;
                    paste_admitted |= edits.requested_paste_admitted;
                    let queued = crate::child_view::begin_queued_edit_events(
                        ui.ctx(),
                        &mut draft.edit_events,
                    );
                    Some((queued, edits))
                } else {
                    None
                };
                if let Some(clicked) = review_card(
                    ui.ctx(),
                    &mut app.tex_refactor,
                    &app.settings,
                    ui.max_rect(),
                ) {
                    action = Some(merge_action(action, clicked));
                }
                if action.is_some()
                    || paste_requested
                    || paste_admitted
                    || (pending_paste.is_some() && !matches!(app.tex_refactor, State::Naming(_)))
                {
                    let phase = std::mem::discriminant(&app.tex_refactor);
                    app.after_child_paint(ui.ctx(), move |app, context| {
                        if matches!(action, Some(Action::Cancel))
                            || std::mem::discriminant(&app.tex_refactor) == phase
                        {
                            app.apply_tex_refactor_action(
                                action,
                                paste_requested,
                                paste_admitted,
                                context,
                            );
                        }
                    });
                }
            },
        );
    }

    fn apply_tex_refactor_action(
        &mut self,
        action: Option<Action>,
        paste_requested: bool,
        paste_admitted: bool,
        context: &egui::Context,
    ) {
        let child = scoped_child_viewport_id(context, SALT);
        if !matches!(self.tex_refactor, State::Naming(_)) || paste_admitted {
            self.retire_tex_refactor_paste(context);
        }
        match action {
            Some(Action::Cancel) => self.close_tex_refactor(context),
            Some(Action::Preview) => {
                self.preview_tex_refactor(context);
                if !matches!(self.tex_refactor, State::Naming(_)) {
                    self.retire_tex_refactor_paste(context);
                }
            }
            Some(Action::Accept) => {
                let result = if matches!(self.tex_refactor, State::ReviewingRename(_)) {
                    self.accept_reference_rename(context)
                } else {
                    self.accept_tex_refactor()
                };
                if result.is_ok() && !self.tex_refactor.visible() {
                    self.close_tex_refactor(context);
                    self.focus_source_editor(context);
                }
            }
            None if paste_requested => self.request_widget_paste(context, child),
            None => {}
        }
        if self.tex_refactor.visible() {
            context.request_repaint_of(child);
        }
    }

    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn tex_refactor_inspection(&self) -> serde_json::Value {
        serde_json::json!({
            "visible": self.tex_refactor.visible(),
            "phase": self.tex_refactor.phase(),
            "current": self.tex_refactor.owner().is_some_and(|owner| owner.current(self)),
            "draft": match &self.tex_refactor {
                State::Naming(draft) => Some(serde_json::json!({
                    "definition": crate::desktop_test::fingerprint(&draft.declaration),
                    "has_error": draft.error.is_some(),
                })),
                _ => None,
            },
            "comparison": match &self.tex_refactor {
                State::Reviewing(review) => Some(serde_json::json!({
                    "before": crate::desktop_test::fingerprint(review.target.snapshot.source()),
                    "after": crate::desktop_test::fingerprint(review.plan.preview()),
                    "occurrences": review.plan.occurrences(),
                })),
                _ => None,
            },
        })
    }
}

#[derive(Clone, Copy)]
enum Action {
    Cancel,
    Preview,
    Accept,
}

/// Cancellation is absorbing within one native input batch, including a late
/// button release delivered together with Escape or a native close event.
fn merge_action(current: Option<Action>, incoming: Action) -> Action {
    if matches!(current, Some(Action::Cancel)) || matches!(incoming, Action::Cancel) {
        Action::Cancel
    } else {
        incoming
    }
}

fn review_card(
    context: &egui::Context,
    state: &mut State,
    settings: &AppSettings,
    bounds: Rect,
) -> Option<Action> {
    let style = context.style_of(context.theme());
    let mut action = None;
    egui::Area::new(viewport_scoped_id(context, "tex-refactor-card"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(context, |ui| {
            theme::dialog_card_frame(&style).show(ui, |ui| {
                ui.set_width((bounds.width() - 48.0).clamp(1.0, 960.0));
                // Area can retain its initial/naming size. Reset the content
                // limit from this child's actual viewport before scrolling so
                // the diff and footer can grow without stale clip feedback.
                let maximum = (bounds.height() - 48.0).max(1.0);
                ui.set_max_height(maximum);
                egui::ScrollArea::vertical()
                    .id_salt("tex-refactor-card-scroll")
                    .max_height(maximum)
                    .show(ui, |ui| {
                        action = review_ui(ui, state, settings, bounds.height());
                    });
            });
        });
    action
}

#[cfg(test)]
fn record_review_hit(name: &'static str, response: &egui::Response) {
    response.ctx.data_mut(|data| {
        data.insert_temp(
            egui::Id::new(("tex-refactor-hit", name)),
            response.interact_rect,
        );
    });
}

fn review_ui(
    ui: &mut egui::Ui,
    state: &mut State,
    settings: &AppSettings,
    height: f32,
) -> Option<Action> {
    let mut action = None;
    match state {
        State::Closed => return None,
        State::Naming(draft) if draft.rename.is_some() => {
            let symbol = draft.rename.as_ref().unwrap();
            ui.strong(symbol.kind.title());
            let label = ui.label("New key");
            let mut output = egui::TextEdit::singleline(&mut draft.declaration)
                .id_salt("reference-rename-key")
                .code_editor()
                .desired_width(f32::INFINITY)
                .show(ui);
            let input = output.response.response.labelled_by(label.id);
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::observe("tex_refactor.rename_key", &input);
            if let Some(name) = draft.initial_name.take() {
                output.state.cursor.set_char_range(Some(CCursorRange::two(
                    CCursor::new(name.start),
                    CCursor::new(name.end),
                )));
                output.state.store(ui.ctx(), input.id);
                input.request_focus();
            }
            if input.changed() {
                draft.error = None;
            }
            if let Some(error) = &draft.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        }
        State::Naming(draft) => {
            ui.strong(Operation::Extract.title());
            let label = ui.label("Command definition");
            let mut output = egui::TextEdit::multiline(&mut draft.declaration)
                .id_salt("tex-refactor-definition")
                .code_editor()
                .desired_width(f32::INFINITY)
                .desired_rows(3)
                .show(ui);
            let definition = output.response.response.labelled_by(label.id);
            #[cfg(test)]
            record_review_hit("definition", &definition);
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::observe("tex_refactor.definition", &definition);
            if let Some(name) = draft.initial_name.take() {
                output.state.cursor.set_char_range(Some(CCursorRange::two(
                    CCursor::new(name.start),
                    CCursor::new(name.end),
                )));
                output.state.clone().store(ui.ctx(), definition.id);
                definition.request_focus();
            }
            if definition.changed() {
                draft.error = None;
                // The suggested name is selected without its control-word
                // prefix. Accept a typed or pasted leading slash as well.
                if draft.declaration.starts_with(r"\newcommand{\\") {
                    draft.declaration.remove(r"\newcommand{".len());
                    if let Some(mut range) = output.state.cursor.char_range() {
                        for cursor in [&mut range.primary, &mut range.secondary] {
                            if cursor.index.0 > r"\newcommand{".len() {
                                cursor.index.0 -= 1;
                            }
                        }
                        output.state.cursor.set_char_range(Some(range));
                        output.state.clone().store(ui.ctx(), definition.id);
                    }
                }
            }
            let selection = output
                .state
                .cursor
                .range(&output.galley)
                .filter(|range| !range.is_empty())
                .and_then(|range| {
                    let range = range.as_sorted_char_range();
                    Some(
                        byte_offset(&draft.declaration, range.start.0)?
                            ..byte_offset(&draft.declaration, range.end.0)?,
                    )
                });
            ui.horizontal_wrapped(|ui| {
                let button =
                    ui.add_enabled(selection.is_some(), egui::Button::new("Make argument"));
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("tex_refactor.argument", &button);
                if button.clicked()
                    && let Some(selection) = selection
                {
                    match crate::tex::refactor::make_argument(&draft.declaration, selection) {
                        Ok(declaration) => {
                            draft.declaration = declaration;
                            draft.error = None;
                            output.state.cursor.set_char_range(None);
                            output.state.clone().store(ui.ctx(), definition.id);
                            definition.request_focus();
                        }
                        Err(error) => draft.error = Some(error),
                    }
                }
                ui.weak("Select text in the command body to make it an argument.");
            });
            if let Some(error) = &draft.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        }
        State::Reviewing(review) => {
            ui.horizontal(|ui| {
                ui.strong(review.plan.label());
                if review.plan.occurrences() > 1 {
                    ui.label(format!("{} uses", review.plan.occurrences()));
                }
            });
            liquid::comparison_headers(ui, settings.git_diff_style);
            ui.allocate_ui(
                Vec2::new(ui.available_width(), (height - 190.0).clamp(40.0, 520.0)),
                |ui| {
                    let id = viewport_scoped_id(ui.ctx(), "tex-refactor-diff");
                    review.present(ui, id);
                    let viewport = full_view::show_styled_comparison(
                        ui,
                        &review.diff,
                        id,
                        Path::new("refactoring.tex"),
                        settings,
                    );
                    #[cfg(any(test, all(feature = "desktop-ui-tests", target_os = "macos")))]
                    let response = ui.interact(viewport, id.with("observed"), Sense::hover());
                    #[cfg(test)]
                    record_review_hit("diff", &response);
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    crate::desktop_test::observe("tex_refactor.diff", &response);
                    #[cfg(not(any(test, all(feature = "desktop-ui-tests", target_os = "macos"))))]
                    let _ = viewport;
                },
            );
        }
        State::ScanningRename(_) => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Finding declarations and references");
            });
        }
        State::ReviewingRename(review) => review.show(ui, settings, height),
        State::Rejected { message, .. } => {
            ui.strong("Cannot apply refactoring");
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
        State::Stale => {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "The document changed. Close this review and request the refactoring again.",
            );
        }
    }
    ui.separator();
    ui.horizontal(|ui| {
        let naming = matches!(state, State::Naming(_));
        let accept = ui.add_enabled(
            matches!(state, State::Reviewing(_) | State::ReviewingRename(_)) || naming,
            egui::Button::new(if naming { "Preview" } else { "Accept" }),
        );
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe(
            if naming {
                "tex_refactor.preview"
            } else {
                "tex_refactor.accept"
            },
            &accept,
        );
        #[cfg(test)]
        record_review_hit(if naming { "preview" } else { "accept" }, &accept);
        if accept.clicked() {
            action = Some(if naming {
                Action::Preview
            } else {
                Action::Accept
            });
        }
        let cancel = ui.button("Cancel");
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe("tex_refactor.cancel", &cancel);
        #[cfg(test)]
        record_review_hit("cancel", &cancel);
        if cancel.clicked() {
            action = Some(Action::Cancel);
        }
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE: &str = "% café α\r\n\\documentclass{article}\r\n\\newcommand{\\sq}[1]{#1^2}\r\n\\begin{document}\r\n$\\sq{x}_i + \\sq{y}$\r\n\\end{document}\r\n";

    fn fixture(context: &egui::Context, root: &Path) -> (EditorApp, Target) {
        let mut app = EditorApp::dormant_for_tests(context, root.into());
        app.snapshot_scene = None;
        app.settings.auto_save = false;
        let path = root.join("main.tex");
        fs::write(&path, SOURCE).unwrap();
        app.document_mut().replace_loaded_unprojected(
            SOURCE.into(),
            path,
            DocumentKind::Tex,
            Some(fingerprint(SOURCE.as_bytes())),
        );
        app.document_mut().set_history_reset(false);
        let byte = SOURCE.find("$\\sq").unwrap() + 2;
        let location = preview_jump::SourceLocation {
            key: app.document().key(),
            char_index: SOURCE[..byte].chars().count(),
        };
        let target = Target::capture(&app, location, None).unwrap();
        (app, target)
    }

    #[test]
    fn imported_definitions_are_read_only_and_stale_reviews_cannot_apply() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let ctx = egui::Context::default();
        let (mut app, _) = fixture(&ctx, &root);
        let path = root.join("main.tex");
        let macros = root.join("macros.tex");
        let main = SOURCE.replace(r"\newcommand{\sq}[1]{#1^2}", r"\input{macros}");
        let definition = r"\newcommand{\sq}[1]{#1^2}";
        fs::write(&macros, definition).unwrap();
        fs::write(&path, &main).unwrap();
        app.document_mut().replace_loaded_unprojected(
            main.clone(),
            path.clone(),
            DocumentKind::Tex,
            Some(fingerprint(main.as_bytes())),
        );
        app.project_index =
            crate::project_index::analyze_project(&root, &path, &Default::default());
        let pos = main[..main.find(r"\sq{x}").unwrap()].chars().count();
        let target = Target::at_cursor(&app, pos, CCursorRange::one(CCursor::new(pos))).unwrap();
        assert!(
            app.tex_refactor_actions(&target)
                .contains(&Operation::InlineAll)
        );
        app.begin_tex_refactor(target, Operation::InlineAll, &ctx);
        let State::Reviewing(review) = &app.tex_refactor else {
            panic!("expected a review")
        };
        assert_eq!(
            review.plan.preview(),
            main.replace(r"\sq{x}", "x^2").replace(r"\sq{y}", "y^2")
        );
        fs::write(&macros, definition.replace('2', "3")).unwrap();
        assert!(app.accept_tex_refactor().is_err());
        assert_eq!(app.document().source(), &main);
        assert!(matches!(app.tex_refactor, State::Stale));
    }

    fn extraction_target(mut target: Target) -> Target {
        let begin = SOURCE.find("_i").unwrap() + 1;
        let start = SOURCE[..begin].chars().count();
        target.selection_characters = start..start + 1;
        target.cursor = CCursorRange::two(CCursor::new(start + 1), CCursor::new(start));
        target
    }

    #[test]
    fn review_acceptance_is_one_unicode_aware_undo_transaction_and_cannot_reapply() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let (mut app, target) = fixture(&context, root.path());
        let original_cursor = target.cursor;
        app.begin_tex_refactor(target, Operation::Inline, &context);
        let State::Reviewing(review) = &app.tex_refactor else {
            panic!("inline should be reviewable")
        };
        let proposed = review.plan.preview().to_owned();
        assert_ne!(proposed, SOURCE);
        assert_eq!(app.document().source(), SOURCE);
        app.accept_tex_refactor().unwrap();
        assert_eq!(app.document().source(), &proposed);
        let accepted_key = app.document().key();
        app.accept_tex_refactor().unwrap();
        assert_eq!(app.document().key(), accepted_key);
        let undo = app
            .document_mut()
            .history_step(false, CCursorRange::default())
            .unwrap();
        assert_eq!(app.document().source(), SOURCE);
        assert_eq!(undo.cursor, original_cursor);
        assert!(
            app.document_mut()
                .history_step(false, CCursorRange::default())
                .is_none()
        );
        app.document_mut()
            .history_step(true, CCursorRange::default())
            .unwrap();
        assert_eq!(app.document().source(), &proposed);
        assert_eq!(
            fs::read_to_string(root.path().join("main.tex")).unwrap(),
            SOURCE
        );
    }

    #[test]
    fn review_never_revives_after_source_changes_even_when_text_is_restored() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let (mut app, target) = fixture(&context, root.path());
        app.begin_tex_refactor(target, Operation::InlineAll, &context);
        app.document_mut()
            .edit(CCursorRange::default(), |source| source.push('%'));
        assert!(app.update_tex_refactor());
        assert_eq!(app.tex_refactor.phase(), "stale");
        assert!(!app.update_tex_refactor());
        app.document_mut().edit(CCursorRange::default(), |source| {
            source.pop();
        });
        assert!(!app.update_tex_refactor());
        app.accept_tex_refactor().unwrap();
        assert_eq!(app.tex_refactor.phase(), "stale");
        assert_eq!(app.document().source(), SOURCE);
    }

    #[test]
    fn exact_tab_is_required_even_if_a_source_key_matches() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let (mut app, mut target) = fixture(&context, root.path());
        target.tab = target.tab.wrapping_add(1);
        app.begin_tex_refactor(target, Operation::Inline, &context);
        assert_eq!(app.tex_refactor.phase(), "closed");
        assert_eq!(app.document().source(), SOURCE);
    }

    #[test]
    fn late_preview_or_accept_in_another_phase_does_not_consume_current_work() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let (mut app, target) = fixture(&context, root.path());
        app.begin_tex_refactor(target.clone(), Operation::Inline, &context);
        app.preview_tex_refactor(&context);
        assert_eq!(app.tex_refactor.phase(), "reviewing");
        app.close_tex_refactor(&context);
        app.begin_tex_refactor(extraction_target(target), Operation::Extract, &context);
        app.accept_tex_refactor().unwrap();
        assert_eq!(app.tex_refactor.phase(), "naming");
        app.close_tex_refactor(&context);
        app.close_tex_refactor(&context);
        app.preview_tex_refactor(&context);
        assert_eq!(app.tex_refactor.phase(), "closed");
    }

    #[test]
    fn failed_extraction_keeps_its_draft_for_correction_without_editing_source() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let (mut app, target) = fixture(&context, root.path());
        app.begin_tex_refactor(extraction_target(target), Operation::Extract, &context);
        let State::Naming(draft) = &mut app.tex_refactor else {
            panic!()
        };
        draft.declaration = draft.declaration.replace(EXTRACTION_NAME, "bad_name");
        app.preview_tex_refactor(&context);
        let State::Naming(draft) = &mut app.tex_refactor else {
            panic!()
        };
        assert!(draft.error.is_some());
        assert!(draft.declaration.contains(r"\bad_name"));
        assert_eq!(app.document().source(), SOURCE);
    }

    #[test]
    fn extraction_draft_becomes_stale_when_its_owner_changes() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let (mut app, target) = fixture(&context, root.path());
        app.begin_tex_refactor(extraction_target(target), Operation::Extract, &context);
        app.document_mut()
            .edit(CCursorRange::default(), |source| source.push('%'));
        app.preview_tex_refactor(&context);
        assert_eq!(app.tex_refactor.phase(), "stale");
    }

    #[test]
    fn byte_offsets_reject_invalid_scalar_positions_and_preserve_unicode() {
        assert_eq!(byte_offset("α🙂x", 0), Some(0));
        assert_eq!(byte_offset("α🙂x", 1), Some(2));
        assert_eq!(byte_offset("α🙂x", 2), Some(6));
        assert_eq!(byte_offset("α🙂x", 3), Some(7));
        assert_eq!(byte_offset("α🙂x", 4), None);
    }

    #[test]
    fn source_edit_commands_cannot_mutate_the_editor_beneath_a_review() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let (mut app, target) = fixture(&context, root.path());
        app.begin_tex_refactor(target, Operation::Inline, &context);
        let key = app.document().key();
        for command in [
            AppCommand::Undo,
            AppCommand::Redo,
            AppCommand::Cut,
            AppCommand::Paste,
        ] {
            app.execute_app_command(command, &context, None);
            assert_eq!(app.document().key(), key);
            assert_eq!(app.tex_refactor.phase(), "reviewing");
        }
        app.execute_app_command(AppCommand::CloseTab, &context, None);
        assert_eq!(app.tex_refactor.phase(), "closed");
        assert_eq!(app.document().source(), SOURCE);
    }

    #[test]
    fn native_edit_commands_target_the_declaration_and_retire_with_it() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let (mut app, target) = fixture(&context, root.path());
        app.begin_tex_refactor(extraction_target(target), Operation::Extract, &context);
        let child = scoped_child_viewport_id(&context, SALT);
        app.route_tex_refactor_edit_command(AppCommand::Cut, &context, context.viewport_id());
        app.route_tex_refactor_edit_command(AppCommand::SelectAll, &context, child);
        app.route_tex_refactor_edit_command(AppCommand::Undo, &context, child);
        app.route_tex_refactor_edit_command(AppCommand::Paste, &context, child);
        let State::Naming(draft) = &app.tex_refactor else {
            panic!()
        };
        assert!(matches!(
            draft.edit_events.as_slice(),
            [
                egui::Event::Key {
                    key: egui::Key::A,
                    ..
                },
                egui::Event::Key {
                    key: egui::Key::Z,
                    ..
                }
            ]
        ));
        assert_eq!(app.pending_widget_paste.unwrap().viewport, child);
        assert_eq!(app.document().source(), SOURCE);

        app.close_tex_refactor(&context);
        assert!(app.pending_widget_paste.is_none());
        app.route_tex_refactor_edit_command(AppCommand::Paste, &context, child);
        assert!(app.pending_widget_paste.is_none());
        assert_eq!(app.document().source(), SOURCE);
    }

    #[test]
    fn context_actions_only_render_applicable_rows_and_share_geometry() {
        use egui_kittest::{Harness, kittest::Queryable as _};
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let (app, target) = fixture(&context, root.path());
        let menu = MenuTarget::capture(&app, target.clone()).unwrap();
        assert_eq!(menu.actions, [Operation::Inline, Operation::InlineAll]);
        let mut harness = Harness::builder()
            .with_size(Vec2::new(800.0, 850.0))
            .build_ui_state(
                |ui, state: &mut (Box<MenuTarget>, Option<EditorMenuAction>)| {
                    show_editor_context_menu_ui(
                        ui,
                        EditorContextMenuOptions {
                            can_undo: false,
                            can_redo: false,
                            has_selection: state.0.target.has_selection(),
                            can_format: true,
                            can_sync_preview: false,
                            link: None,
                            table: None,
                            math: None,
                            liquid_selection: None,
                            diagnostic_fix: None,
                            refactor: Some(&state.0),
                        },
                        &AppSettings::default().effective_shortcuts(),
                        &mut state.1,
                    );
                },
                (menu, None),
            );
        harness.run_steps(3);
        assert!(
            harness
                .query_by_label_contains(Operation::Extract.label())
                .is_none()
        );
        assert!(
            harness
                .query_by_label_contains(Operation::AddLabel.label())
                .is_none()
        );
        let bindings = AppSettings::default().effective_shortcuts();
        let ordinary =
            editor_menu_row_specs(false, false, None, true, &[], &bindings, &|_| String::new());
        let actions = &harness.state().0.actions;
        let extended = editor_menu_row_specs(false, false, None, true, actions, &bindings, &|_| {
            String::new()
        });
        assert_eq!(extended.len(), ordinary.len() + actions.len());
        for operation in actions {
            assert!(extended.iter().any(|row| row.label == operation.label()));
        }
        harness
            .get_by_label_contains(Operation::InlineAll.label())
            .click();
        harness.run_steps(2);
        assert_eq!(
            harness.state().1,
            Some(EditorMenuAction::Refactor(target, Operation::InlineAll))
        );
    }

    #[test]
    fn label_actions_distinguish_theorem_prose_and_already_labelled_targets() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let (mut app, _) = fixture(&context, root.path());
        let source = r"\documentclass{article}
\newtheorem{result}{Theorem}
\begin{document}
Ordinary prose.
\begin{result}
An unlabeled theorem.
% A protected comment inside the theorem.
\end{result}
\begin{result}\label{thm:already-labelled}
An already labeled theorem.
\end{result}
\end{document}";
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            root.path().join("main.tex"),
            DocumentKind::Tex,
            None,
        );
        for (fragment, label_here) in [
            ("Ordinary prose", false),
            ("An unlabeled theorem", true),
            ("A protected comment", false),
            ("An already labeled theorem", false),
        ] {
            let caret = source.find(fragment).unwrap();
            app.store_editor_cursor(&context, CCursorRange::one(CCursor::new(caret)));
            let target = app.tex_refactor_target_at_cursor(&context).unwrap();
            let actions = app.tex_refactor_actions(&target);
            assert_eq!(
                actions.contains(&Operation::AddLabel),
                label_here,
                "{fragment}"
            );
            assert!(actions.contains(&Operation::AddLabels));
        }
    }

    #[test]
    fn numbered_reference_requires_a_completed_current_artifact() {
        use crate::tex::labels::{AuxRecord, CompiledLabels, aux_record};

        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let (mut app, _) = fixture(&context, root.path());
        let source = "\\begin{document}\nSee Theorem 3.12.\n\\end{document}";
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            root.path().join("main.tex"),
            DocumentKind::Tex,
            None,
        );
        app.tabs.adopt_active_preview();
        let caret = source.find("3.12").unwrap();
        app.store_editor_cursor(&context, CCursorRange::one(CCursor::new(caret)));
        let target = app.tex_refactor_target_at_cursor(&context).unwrap();
        let revision = app.preview_document_revision();
        let Some(AuxRecord::Label(key, label)) = aux_record(r"\newlabel{thm:current}{{3.12}{1}}")
        else {
            panic!("fixture should be a label");
        };
        let mut labels = CompiledLabels::default();
        labels.record(key, label);
        let labels = Arc::new(labels);
        let pdf = Arc::from(b"tex PDF".as_slice());

        app.preview.accept_compiler_artifact(
            ArtifactKey::unversioned(revision.wrapping_sub(1)),
            Arc::clone(&pdf),
            Some(Arc::clone(&labels)),
        );
        app.preview.status = PreviewStatus::Ready(Duration::ZERO);
        assert!(
            !app.tex_refactor_actions(&target)
                .contains(&Operation::ConvertReference)
        );

        app.preview
            .accept_compiler_artifact(ArtifactKey::unversioned(revision), pdf, Some(labels));
        app.preview.status = PreviewStatus::Compiling;
        assert!(
            !app.tex_refactor_actions(&target)
                .contains(&Operation::ConvertReference)
        );

        app.preview.status = PreviewStatus::Ready(Duration::ZERO);
        assert!(
            app.tex_refactor_actions(&target)
                .contains(&Operation::ConvertReference)
        );
        assert!(
            app.project_refactoring(&target, Operation::ConvertReference)
                .unwrap()
                .preview()
                .contains(r"Theorem \ref{thm:current}")
        );
    }

    #[test]
    fn review_cancel_control_retires_the_proposal_without_editing_source() {
        use egui_kittest::{Harness, kittest::Queryable as _};
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let (mut app, target) = fixture(&context, root.path());
        app.begin_tex_refactor(target, Operation::Inline, &context);
        let mut harness = Harness::builder()
            .with_size(Vec2::new(1000.0, 850.0))
            .build_ui_state(
                |ui, state: &mut (EditorApp, bool)| {
                    let (app, fonts_ready) = state;
                    if !*fonts_ready {
                        theme::configure_editor_fonts(
                            ui.ctx(),
                            Default::default(),
                            Default::default(),
                            false,
                            400,
                            400,
                            None,
                        );
                        *fonts_ready = true;
                        return;
                    }
                    if let Some(action) = review_ui(ui, &mut app.tex_refactor, &app.settings, 800.0)
                    {
                        match action {
                            Action::Accept => {
                                app.accept_tex_refactor().unwrap();
                            }
                            Action::Cancel => app.tex_refactor = State::Closed,
                            Action::Preview => app.preview_tex_refactor(ui.ctx()),
                        }
                    }
                },
                (app, false),
            );
        harness.run_steps(3);
        harness.get_by_label("Cancel").click();
        harness.run_steps(2);
        assert_eq!(harness.state().0.document().source(), SOURCE);
        assert_eq!(harness.state().0.tex_refactor.phase(), "closed");
    }

    #[test]
    fn every_visible_refactor_phase_locks_source_until_its_cancel_transition() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let (mut app, target) = fixture(&context, root.path());
        let key = app.document().key();
        for (operation, reject, expected) in [
            (Operation::Extract, false, "naming"),
            (Operation::Inline, false, "reviewing"),
            (Operation::Inline, true, "rejected"),
        ] {
            let mut requested = target.clone();
            if reject {
                requested.caret_character = 0;
            }
            if operation == Operation::Extract {
                requested = extraction_target(requested);
            }
            app.begin_tex_refactor(requested, operation, &context);
            assert_eq!(app.tex_refactor.phase(), expected);
            assert!(app.source_edit_blocked());
            app.insert_editor_text(&context, "unrequested edit");
            app.begin_tex_refactor(target.clone(), Operation::InlineAll, &context);
            assert_eq!(app.document().key(), key);
            assert_eq!(app.document().source(), SOURCE);
            assert_eq!(app.tex_refactor.phase(), expected);
            app.close_tex_refactor(&context);
            assert!(!app.source_edit_blocked());
        }
        app.begin_tex_refactor(target, Operation::Inline, &context);
        app.document_mut()
            .edit(CCursorRange::default(), |source| source.push('%'));
        app.update_tex_refactor();
        let changed = app.document().key();
        assert_eq!(app.tex_refactor.phase(), "stale");
        assert!(app.source_edit_blocked());
        app.insert_editor_text(&context, "unrequested edit");
        assert_eq!(app.document().key(), changed);
        assert_eq!(app.document().source(), &format!("{SOURCE}%"));
        app.close_tex_refactor(&context);
        assert!(!app.source_edit_blocked());
    }

    #[test]
    fn an_admitted_pending_tex_formatter_cannot_edit_or_save_beneath_review() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let (mut app, target) = fixture(&context, root.path());
        let key = app.document().key();
        let cursor = CCursorRange::two(CCursor::new(12), CCursor::new(3));
        app.store_editor_cursor(&context, cursor);
        let mut settings = app.settings.tex.clone();
        settings.texlab_enabled = false;
        settings.lint = false;
        settings.formatter = crate::tex::settings::Formatter::Disabled;
        let uri: String = url::Url::from_file_path(root.path().join("main.tex"))
            .unwrap()
            .into();
        app.tex_service.synchronize(
            crate::tex::Snapshot {
                generation: Generation(0),
                key,
                uri: uri.clone(),
                source: SOURCE.into(),
                root: root.path().into(),
                settings,
                tools: app.tex_tools.clone(),
            },
            crate::worker::RepaintTarget::current(&context),
        );
        let generation = app.tex_service.identity().unwrap().generation;
        let token = app.formatting.request(key, formatting::Intent::Save);
        app.begin_tex_refactor(target, Operation::Inline, &context);
        assert!(app.source_edit_blocked());
        assert!(app.editor_accepts_reply(
            crate::tinymist_sync::ReplyIdentity {
                generation,
                uri: &uri,
                version: revision_as_i32(key.revision),
                key,
            },
            key,
        ));
        app.receive_formatted_document(
            &context,
            generation,
            &uri,
            revision_as_i32(key.revision),
            token,
            vec![LspTextEdit {
                range: LspRange {
                    start: lsp_position_at_scalar(SOURCE, ScalarOffset::new(0)),
                    end: lsp_position_at_scalar(SOURCE, ScalarOffset::new(SOURCE.chars().count())),
                },
                new_text: "Formatter must not replace this source.".into(),
            }],
        );
        assert_eq!(app.document().key(), key);
        assert_eq!(app.document().source(), SOURCE);
        assert_eq!(app.editor_snapshot(&context).cursor, cursor);
        assert_eq!(app.tex_refactor.phase(), "reviewing");
        assert!(app.formatting.request_key().is_none());
        assert!(!app.formatting.saves_after_reply());
        assert!(!app.local_save.is_running());
        assert_eq!(
            fs::read_to_string(root.path().join("main.tex")).unwrap(),
            SOURCE
        );
        app.close_tex_refactor(&context);
        assert!(!app.source_edit_blocked());
    }

    #[test]
    fn a_late_change_opens_with_three_context_lines_and_preserves_crlf() {
        let lines: Vec<_> = (0..600).map(|line| format!("line {line:03}\r\n")).collect();
        let before = lines.concat();
        let after = before.replace("line 500\r\n", "changed 500\r\n");
        let diff = review_diff(&before, &after);
        assert_eq!(diff.before, lines[497..504].concat());
        assert_eq!(diff.current, diff.before.replace("line 500", "changed 500"));
        assert_eq!(diff.pairs.iter().position(|pair| pair.changed), Some(3));
        assert_eq!(diff.pairs.iter().filter(|pair| pair.changed).count(), 1);
        assert!(!diff.before.contains("line 000"));
        assert!(!diff.before.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn separate_changed_hunks_keep_every_intervening_unchanged_line() {
        let lines: Vec<_> = (0..600).map(|line| format!("line {line:03}\n")).collect();
        let before = lines.concat();
        let after = before
            .replace("line 005\n", "changed 005\n")
            .replace("line 500\n", "changed 500\n");
        let diff = review_diff(&before, &after);
        assert_eq!(diff.before, lines[2..504].concat());
        assert_eq!(
            diff.current,
            diff.before
                .replace("line 005", "changed 005")
                .replace("line 500", "changed 500")
        );
        assert!(diff.before.contains("line 250\n"));
        assert_eq!(diff.pairs.iter().filter(|pair| pair.changed).count(), 2);
    }

    #[test]
    fn inserted_and_deleted_alignment_rows_keep_context_on_both_sides() {
        let before = "zero\none\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\n";
        let inserted = before.replace("five\n", "inserted\nfive\n");
        let diff = review_diff(before, &inserted);
        assert_eq!(diff.before, "two\nthree\nfour\nfive\nsix\nseven\n");
        assert_eq!(
            diff.current,
            "two\nthree\nfour\ninserted\nfive\nsix\nseven\n"
        );
        assert_eq!(diff.pairs.iter().filter(|pair| pair.changed).count(), 1);
        let removed = before.replace("five\n", "");
        let diff = review_diff(before, &removed);
        assert_eq!(diff.before, "two\nthree\nfour\nfive\nsix\nseven\neight\n");
        assert_eq!(diff.current, "two\nthree\nfour\nsix\nseven\neight\n");
        assert_eq!(diff.pairs.iter().filter(|pair| pair.changed).count(), 1);
    }

    #[test]
    fn review_context_handles_empty_and_unchanged_documents_and_eof_without_newline() {
        for (before, after) in [
            ("", ""),
            ("", "inserted\n"),
            ("removed\r\n", ""),
            ("same\r\n", "same\r\n"),
            ("head\n\n\ntail", "head\nnew\n\ntail"),
        ] {
            let diff = review_diff(before, after);
            assert_eq!(diff.before, before);
            assert_eq!(diff.current, after);
        }
    }

    #[test]
    fn cancellation_wins_over_other_actions_in_any_input_batch_order() {
        for events in [
            vec![Action::Cancel, Action::Accept],
            vec![Action::Accept, Action::Cancel],
            vec![Action::Cancel, Action::Preview, Action::Accept],
            vec![Action::Preview, Action::Cancel, Action::Accept],
            vec![Action::Cancel, Action::Cancel],
        ] {
            let mut chosen = None;
            for event in events {
                chosen = Some(merge_action(chosen, event));
            }
            assert!(matches!(chosen, Some(Action::Cancel)));
        }
        assert!(matches!(merge_action(None, Action::Accept), Action::Accept));
        assert!(matches!(
            merge_action(None, Action::Preview),
            Action::Preview
        ));
    }

    #[test]
    fn a_new_review_resets_scroll_once_and_repeated_paints_keep_user_scroll() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let (mut app, target) = fixture(&context, root.path());
        let key = app.document().key();
        let id = egui::Id::new("presentation-test");
        let mut scroll_ids = [egui::Id::NULL; 2];
        let mut paint = |app: &mut EditorApp| {
            context
                .run_ui(egui::RawInput::default(), |ui| {
                    scroll_ids = ["version-comparison-scroll", "unified-comparison-scroll"]
                        .map(|salt| ui.make_persistent_id(egui::IdSalt::new(id.with(salt))));
                    let State::Reviewing(review) = &mut app.tex_refactor else {
                        panic!()
                    };
                    review.present(ui, id);
                })
                .drop_without_applying_deltas();
            scroll_ids
        };
        app.begin_tex_refactor(target.clone(), Operation::Inline, &context);
        let ids = paint(&mut app);
        for scroll in ids {
            assert_eq!(
                egui::scroll_area::State::load(&context, scroll)
                    .unwrap()
                    .offset,
                Vec2::ZERO
            );
            let mut state = egui::scroll_area::State::default();
            state.offset = Vec2::new(300.0, 1700.0);
            state.store(&context, scroll);
        }
        assert_eq!(paint(&mut app), ids);
        for scroll in ids {
            assert_eq!(
                egui::scroll_area::State::load(&context, scroll)
                    .unwrap()
                    .offset,
                Vec2::new(300.0, 1700.0)
            );
        }
        app.close_tex_refactor(&context);
        app.begin_tex_refactor(target, Operation::InlineAll, &context);
        assert_eq!(paint(&mut app), ids);
        for scroll in ids {
            assert_eq!(
                egui::scroll_area::State::load(&context, scroll)
                    .unwrap()
                    .offset,
                Vec2::ZERO
            );
        }
        assert_eq!(app.document().key(), key);
        assert_eq!(app.document().source(), SOURCE);
    }

    #[test]
    fn production_card_keeps_review_footer_visible_after_initial_and_naming_layouts() {
        use egui_kittest::{Harness, kittest::Queryable as _};
        for size in [
            Vec2::new(1512.0, 829.0),
            Vec2::new(800.0, 500.0),
            Vec2::new(640.0, 360.0),
        ] {
            for style in crate::settings::GitDiffStyle::ALL {
                for grows_from_naming in [false, true] {
                    let root = tempfile::tempdir().unwrap();
                    let context = egui::Context::default();
                    let (mut app, mut target) = fixture(&context, root.path());
                    app.settings.git_diff_style = style;
                    if grows_from_naming {
                        let source = SOURCE
                            .replace("\\end{document}", "$a^{x_i+\\alpha}+z$\r\n\\end{document}");
                        let path = root.path().join("main.tex");
                        fs::write(&path, &source).unwrap();
                        app.document_mut().replace_loaded_unprojected(
                            source.clone(),
                            path,
                            DocumentKind::Tex,
                            Some(fingerprint(source.as_bytes())),
                        );
                        let byte = source.find("x_i+\\alpha").unwrap();
                        let start = source[..byte].chars().count();
                        target = Target::capture(
                            &app,
                            preview_jump::SourceLocation {
                                key: app.document().key(),
                                char_index: start,
                            },
                            None,
                        )
                        .unwrap();
                        target.selection_characters = start..start + "x_i+\\alpha".chars().count();
                        app.begin_tex_refactor(target, Operation::Extract, &context);
                    } else {
                        app.begin_tex_refactor(target, Operation::Inline, &context);
                    }
                    let source = app.document().source().to_owned();
                    let mut harness = Harness::builder().with_size(size).build_ui_state(
                        |ui, state: &mut (EditorApp, bool)| {
                            let (app, fonts_ready) = state;
                            if !*fonts_ready {
                                theme::configure_editor_fonts(
                                    ui.ctx(),
                                    Default::default(),
                                    Default::default(),
                                    false,
                                    400,
                                    400,
                                    None,
                                );
                                *fonts_ready = true;
                                return;
                            }
                            if let Some(action) = review_card(
                                ui.ctx(),
                                &mut app.tex_refactor,
                                &app.settings,
                                ui.max_rect(),
                            ) {
                                match action {
                                    Action::Preview => app.preview_tex_refactor(ui.ctx()),
                                    Action::Accept => {
                                        app.accept_tex_refactor().unwrap();
                                    }
                                    Action::Cancel => app.close_tex_refactor(ui.ctx()),
                                }
                            }
                        },
                        (app, false),
                    );
                    harness.run_steps(3);
                    if grows_from_naming {
                        let State::Naming(draft) = &mut harness.state_mut().0.tex_refactor else {
                            panic!()
                        };
                        draft.declaration = draft.declaration.replace(EXTRACTION_NAME, "energy");
                        harness.get_by_label("Preview").click();
                        harness.run_steps(3);
                    }
                    assert_eq!(harness.state().0.tex_refactor.phase(), "reviewing");
                    let bounds = Rect::from_min_size(Pos2::ZERO, size);
                    let hit = |name| {
                        harness
                            .ctx
                            .data(|data| {
                                data.get_temp::<Rect>(egui::Id::new(("tex-refactor-hit", name)))
                            })
                            .unwrap()
                    };
                    let diff = hit("diff");
                    for name in ["diff", "accept", "cancel"] {
                        let rect = hit(name);
                        assert!(
                            rect.is_finite() && rect.is_positive(),
                            "{size:?} {style:?} naming={grows_from_naming}: {name} clipped to {rect:?}"
                        );
                        assert!(
                            bounds.contains_rect(rect),
                            "{name} must stay in the actual child viewport"
                        );
                    }
                    assert!(hit("accept").top() >= diff.bottom());
                    assert!(hit("cancel").top() >= diff.bottom());
                    harness.get_by_label("Cancel").click();
                    harness.run_steps(2);
                    assert_eq!(harness.state().0.tex_refactor.phase(), "closed");
                    assert_eq!(harness.state().0.document().source(), &source);
                }
            }
        }
    }
}
