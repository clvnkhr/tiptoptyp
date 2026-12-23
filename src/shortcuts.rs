//! Validated, user-configurable application keyboard shortcuts.
//!
//! Persisted settings contain only overrides keyed by stable action IDs.  An
//! effective binding set overlays those values on platform defaults and owns
//! collision resolution, so egui routing and native menus can consume the
//! same result.

use std::{collections::BTreeMap, fmt};

use eframe::egui::{self, KeyboardShortcut, Modifiers};
use serde::{Deserialize, Deserializer, Serialize};

use crate::tex::autofix::Rule;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum QuickFixSlot {
    One,
    Two,
    Three,
    Four,
    Five,
    Six,
    Seven,
    Eight,
    Nine,
    RenameLabel,
    RenameCitation,
    SizeBrackets,
}

impl QuickFixSlot {
    pub(crate) const ALL: [Self; 12] = [
        Self::One,
        Self::Two,
        Self::Three,
        Self::Four,
        Self::Five,
        Self::Six,
        Self::Seven,
        Self::Eight,
        Self::Nine,
        Self::RenameLabel,
        Self::RenameCitation,
        Self::SizeBrackets,
    ];
    pub(crate) const MATH: [Self; 7] = [
        Self::One,
        Self::Two,
        Self::Three,
        Self::Four,
        Self::Five,
        Self::Six,
        Self::Seven,
    ];

    const KEYS: [egui::Key; 12] = [
        egui::Key::Num1,
        egui::Key::Num2,
        egui::Key::Num3,
        egui::Key::Num4,
        egui::Key::Num5,
        egui::Key::Num6,
        egui::Key::Num7,
        egui::Key::Num8,
        egui::Key::Num9,
        egui::Key::H,
        egui::Key::Y,
        egui::Key::G,
    ];
    const OPTIONS: [(&'static str, &'static str); 12] = [
        ("quick_fix.inline", "Inline command"),
        ("quick_fix.inline_all", "Inline all occurrences"),
        ("quick_fix.extract", "Define command from selection"),
        ("quick_fix.toggle_arrow", "Convert arrow"),
        ("quick_fix.add_label", "Add label"),
        ("quick_fix.convert_reference", "Convert reference command"),
        ("quick_fix.unused_labels", "Comment out unused labels"),
        ("quick_fix.unnumber_unused", "Unnumber unused equations"),
        ("quick_fix.add_labels", "Add missing labels"),
        ("quick_fix.rename_label", "Rename LaTeX label"),
        ("quick_fix.rename_citation", "Rename citation key"),
        ("quick_fix.size_brackets", "Convert brackets"),
    ];
    const MATH_OPTIONS: [(&'static str, &'static str); 12] = [
        ("quick_fix.math.option_1", "Math conversion option 1"),
        ("quick_fix.math.option_2", "Math conversion option 2"),
        ("quick_fix.math.option_3", "Math conversion option 3"),
        ("quick_fix.math.option_4", "Math conversion option 4"),
        ("quick_fix.math.option_5", "Math conversion option 5"),
        ("quick_fix.math.option_6", "Math conversion option 6"),
        ("quick_fix.math.option_7", "Math conversion option 7"),
        ("quick_fix.math.option_8", "Math conversion option 8"),
        ("quick_fix.math.option_9", "Math conversion option 9"),
        ("quick_fix.math.option_10", "Math conversion option 10"),
        ("quick_fix.math.option_11", "Math conversion option 11"),
        ("quick_fix.math.option_12", "Math conversion option 12"),
    ];
}

const fn quick_fix_rule(rule: Rule) -> (&'static str, egui::Key) {
    match rule {
        Rule::ReferenceTies => ("quick_fix.rule.reference_ties", egui::Key::R),
        Rule::CitationTies => ("quick_fix.rule.citation_ties", egui::Key::C),
        Rule::DisplayMathParagraphs => ("quick_fix.rule.display_math_paragraphs", egui::Key::P),
        Rule::BlankLinesInKeyValues => ("quick_fix.rule.blank_lines_in_key_values", egui::Key::K),
        Rule::DeprecatedCommands => ("quick_fix.rule.deprecated_commands", egui::Key::F),
        Rule::PrimitiveScripts => ("quick_fix.rule.primitive_scripts", egui::Key::S),
        Rule::DollarDisplayMath => ("quick_fix.rule.dollar_display_math", egui::Key::D),
        Rule::TextEllipses => ("quick_fix.rule.text_ellipses", egui::Key::T),
        Rule::MathEllipses => ("quick_fix.rule.math_ellipses", egui::Key::M),
        Rule::RedundantScriptBraces => ("quick_fix.rule.redundant_script_braces", egui::Key::B),
        Rule::SwallowedSpaces => ("quick_fix.rule.swallowed_spaces", egui::Key::L),
        Rule::SpaceBeforeCommands => ("quick_fix.rule.space_before_commands", egui::Key::W),
        Rule::AbbreviationSpacing => ("quick_fix.rule.abbreviation_spacing", egui::Key::A),
        Rule::StraightQuotes => ("quick_fix.rule.straight_quotes", egui::Key::Q),
        Rule::NumberRangeDashes => ("quick_fix.rule.number_range_dashes", egui::Key::N),
        Rule::MultiplicationSigns => ("quick_fix.rule.multiplication_signs", egui::Key::X),
        Rule::MathOperatorNames => ("quick_fix.rule.math_operator_names", egui::Key::O),
        Rule::ExtraMathLinebreaks => ("quick_fix.rule.extra_math_linebreaks", egui::Key::E),
        Rule::LabelPositions => ("quick_fix.rule.label_positions", egui::Key::I),
        Rule::ObsoleteEnvironments => ("quick_fix.rule.obsolete_environments", egui::Key::V),
        Rule::DeprecatedSuppressions => ("quick_fix.rule.deprecated_suppressions", egui::Key::U),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShortcutScope {
    Application,
    Dialog,
    QuickFix,
    QuickFixMath,
}

/// Stable persisted identities for every payload-free application command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ShortcutAction {
    Settings,
    Help,
    CommandPalette,
    New,
    NewWindow,
    NewFromTemplate,
    MakeDemoFile,
    ComfyPreview,
    Open,
    OpenInNewWindow,
    ChangeWorkspaceRoot,
    Overleaf,
    Save,
    SaveAs,
    RevertTo,
    Rename,
    Packages,
    Git,
    StageHunk,
    UnstageHunk,
    RevertHunk,
    PreviousHunk,
    NextHunk,
    ExportPdf,
    PrintPdf,
    Undo,
    Redo,
    RedoAlternate,
    Cut,
    Copy,
    Paste,
    SelectAll,
    ToggleComment,
    NewTable,
    EditTable,
    LatexDiff,
    TexDocumentation,
    ImportCitation,
    CommentUnusedTexLabels,
    UnnumberUnusedTexEquations,
    AddMissingTexLabels,
    Find,
    FindReplace,
    Format,
    FormatTexCodeBlock,
    Autofix,
    TexQuickFix,
    SyncPreview,
    Panel,
    MaximizePanel,
    Terminal,
    Explorer,
    UndoHistory,
    CompareUndoVersions,
    Code,
    Split,
    Preview,
    Compile,
    ToggleCompilation,
    Complete,
    PointerTooltip,
    CaretTooltip,
    UiScaleIn,
    UiScaleOut,
    PreviewZoomIn,
    PreviewZoomOut,
    PreviewZoomReset,
    Minimize,
    ToggleFullscreen,
    CloseWindow,
    CloseTab,
    NextTab,
    PreviousTab,
    CaptureUi,
    KeyboardShortcuts,
    ToggleTexMode,
    UseTabForPreview,
    ToggleFold,
    CollapseAll,
    ExpandAll,
    FindNext,
    FindPrevious,
    ReplaceOne,
    ReplaceAll,
    ToggleFindCase,
    ToggleFindRegex,
    PreviewPreviousPage,
    PreviewNextPage,
    PreviewFitWidth,
    ExplorerSearch,
    FocusEditor,
    ToggleVimMode,
    RefreshWorkspace,
    StatusHistory,
    ToggleLineWrap,
    ToggleLineNumbers,
    ToggleStickyContext,
    UiScaleReset,
    WindowColor,
    WindowTheme,
    FileMenu,
    EditMenu,
    ViewMenu,
    AcceptDialog,
    CancelDialog,
    BackDialog,
    QuickFixRule(Rule),
    QuickFixOption(QuickFixSlot),
    QuickFixMath,
    QuickFixMathOption(QuickFixSlot),
}

impl ShortcutAction {
    const APPLICATION: [Self; 103] = [
        Self::Settings,
        Self::Help,
        Self::CommandPalette,
        Self::New,
        Self::NewWindow,
        Self::NewFromTemplate,
        Self::MakeDemoFile,
        Self::ComfyPreview,
        Self::Open,
        Self::OpenInNewWindow,
        Self::ChangeWorkspaceRoot,
        Self::Overleaf,
        Self::Save,
        Self::SaveAs,
        Self::RevertTo,
        Self::Rename,
        Self::Packages,
        Self::Git,
        Self::StageHunk,
        Self::UnstageHunk,
        Self::RevertHunk,
        Self::PreviousHunk,
        Self::NextHunk,
        Self::ExportPdf,
        Self::PrintPdf,
        Self::Undo,
        Self::Redo,
        Self::RedoAlternate,
        Self::Cut,
        Self::Copy,
        Self::Paste,
        Self::SelectAll,
        Self::ToggleComment,
        Self::NewTable,
        Self::EditTable,
        Self::LatexDiff,
        Self::TexDocumentation,
        Self::ImportCitation,
        Self::CommentUnusedTexLabels,
        Self::UnnumberUnusedTexEquations,
        Self::AddMissingTexLabels,
        Self::Find,
        Self::FindReplace,
        Self::Format,
        Self::FormatTexCodeBlock,
        Self::Autofix,
        Self::TexQuickFix,
        Self::SyncPreview,
        Self::Panel,
        Self::MaximizePanel,
        Self::Terminal,
        Self::Explorer,
        Self::UndoHistory,
        Self::CompareUndoVersions,
        Self::Code,
        Self::Split,
        Self::Preview,
        Self::Compile,
        Self::ToggleCompilation,
        Self::Complete,
        Self::PointerTooltip,
        Self::CaretTooltip,
        Self::UiScaleIn,
        Self::UiScaleOut,
        Self::PreviewZoomIn,
        Self::PreviewZoomOut,
        Self::PreviewZoomReset,
        Self::Minimize,
        Self::ToggleFullscreen,
        Self::CloseWindow,
        Self::CloseTab,
        Self::NextTab,
        Self::PreviousTab,
        Self::CaptureUi,
        Self::KeyboardShortcuts,
        Self::ToggleTexMode,
        Self::UseTabForPreview,
        Self::ToggleFold,
        Self::CollapseAll,
        Self::ExpandAll,
        Self::FindNext,
        Self::FindPrevious,
        Self::ReplaceOne,
        Self::ReplaceAll,
        Self::ToggleFindCase,
        Self::ToggleFindRegex,
        Self::PreviewPreviousPage,
        Self::PreviewNextPage,
        Self::PreviewFitWidth,
        Self::ExplorerSearch,
        Self::FocusEditor,
        Self::ToggleVimMode,
        Self::RefreshWorkspace,
        Self::StatusHistory,
        Self::ToggleLineWrap,
        Self::ToggleLineNumbers,
        Self::ToggleStickyContext,
        Self::UiScaleReset,
        Self::WindowColor,
        Self::WindowTheme,
        Self::FileMenu,
        Self::EditMenu,
        Self::ViewMenu,
    ];

    const DIALOG: [Self; 3] = [Self::CancelDialog, Self::AcceptDialog, Self::BackDialog];
    const COUNT: usize = Self::APPLICATION.len()
        + Self::DIALOG.len()
        + Rule::ALL.len()
        + QuickFixSlot::ALL.len()
        + QuickFixSlot::MATH.len()
        + 1;

    pub(crate) const ALL: [Self; Self::COUNT] = {
        let mut actions = [Self::QuickFixMath; Self::COUNT];
        let mut index = 0;
        while index < Self::APPLICATION.len() {
            actions[index] = Self::APPLICATION[index];
            index += 1;
        }
        let mut dialog = 0;
        while dialog < Self::DIALOG.len() {
            actions[index] = Self::DIALOG[dialog];
            dialog += 1;
            index += 1;
        }
        let mut rule = 0;
        while rule < Rule::ALL.len() {
            actions[index] = Self::QuickFixRule(Rule::ALL[rule]);
            rule += 1;
            index += 1;
        }
        actions[index] = Self::QuickFixMath;
        index += 1;
        let mut slot = 0;
        while slot < QuickFixSlot::ALL.len() {
            actions[index] = Self::QuickFixOption(QuickFixSlot::ALL[slot]);
            slot += 1;
            index += 1;
        }
        let mut slot = 0;
        while slot < QuickFixSlot::MATH.len() {
            actions[index] = Self::QuickFixMathOption(QuickFixSlot::MATH[slot]);
            slot += 1;
            index += 1;
        }
        actions
    };

    const fn scope(self) -> ShortcutScope {
        match self {
            Self::AcceptDialog | Self::CancelDialog | Self::BackDialog => ShortcutScope::Dialog,
            Self::QuickFixRule(_) | Self::QuickFixOption(_) | Self::QuickFixMath => {
                ShortcutScope::QuickFix
            }
            Self::QuickFixMathOption(_) => ShortcutScope::QuickFixMath,
            _ => ShortcutScope::Application,
        }
    }

    pub(crate) const fn is_contextual(self) -> bool {
        !matches!(self.scope(), ShortcutScope::Application)
    }

    fn overlaps(self, other: Self) -> bool {
        !matches!(
            (self.scope(), other.scope()),
            (ShortcutScope::QuickFix, ShortcutScope::QuickFixMath)
                | (ShortcutScope::QuickFixMath, ShortcutScope::QuickFix)
        )
    }

    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Settings => "application.settings",
            Self::Help => "application.help",
            Self::CommandPalette => "application.command_palette",
            Self::New => "file.new",
            Self::NewWindow => "file.new_window",
            Self::NewFromTemplate => "file.new_from_template",
            Self::MakeDemoFile => "file.make_demo_file",
            Self::ComfyPreview => "view.comfy_preview",
            Self::Open => "file.open",
            Self::OpenInNewWindow => "file.open_in_new_window",
            Self::ChangeWorkspaceRoot => "file.change_workspace_root",
            Self::Overleaf => "file.overleaf",
            Self::Save => "file.save",
            Self::SaveAs => "file.save_as",
            Self::RevertTo => "file.revert_to",
            Self::Rename => "file.rename",
            Self::Packages => "view.packages",
            Self::Git => "view.git",
            Self::StageHunk => "git.stage_hunk",
            Self::UnstageHunk => "git.unstage_hunk",
            Self::RevertHunk => "git.revert_hunk",
            Self::PreviousHunk => "git.previous_hunk",
            Self::NextHunk => "git.next_hunk",
            Self::ExportPdf => "file.export_pdf",
            Self::PrintPdf => "file.print_pdf",
            Self::Undo => "edit.undo",
            Self::Redo => "edit.redo",
            Self::RedoAlternate => "edit.redo_alternate",
            Self::Cut => "edit.cut",
            Self::Copy => "edit.copy",
            Self::Paste => "edit.paste",
            Self::SelectAll => "edit.select_all",
            Self::ToggleComment => "edit.toggle_comment",
            Self::NewTable => "edit.new_table",
            Self::EditTable => "edit.edit_table",
            Self::LatexDiff => "file.latexdiff",
            Self::TexDocumentation => "file.texdoc",
            Self::ImportCitation => "file.import_citation",
            Self::CommentUnusedTexLabels => "file.comment_unused_tex_labels",
            Self::UnnumberUnusedTexEquations => "file.unnumber_unused_tex_equations",
            Self::AddMissingTexLabels => "file.add_missing_tex_labels",
            Self::Find => "edit.find",
            Self::FindReplace => "edit.find_replace",
            Self::Format => "edit.format",
            Self::FormatTexCodeBlock => "edit.format_tex_code_block",
            Self::Autofix => "edit.autofix",
            Self::TexQuickFix => "edit.tex_quick_fix",
            Self::SyncPreview => "edit.sync_preview",
            Self::Panel => "view.panel",
            Self::MaximizePanel => "view.maximize_panel",
            Self::Terminal => "view.terminal",
            Self::Explorer => "view.explorer",
            Self::UndoHistory => "view.undo_history",
            Self::CompareUndoVersions => "view.compare_undo_versions",
            Self::Code => "view.code",
            Self::Split => "view.split",
            Self::Preview => "view.preview",
            Self::Compile => "build.compile",
            Self::ToggleCompilation => "build.toggle_automatic_compilation",
            Self::Complete => "editor.complete",
            Self::PointerTooltip => "editor.pointer_tooltip",
            Self::CaretTooltip => "editor.caret_tooltip",
            Self::UiScaleIn => "window.interface_scale_in",
            Self::UiScaleOut => "window.interface_scale_out",
            Self::PreviewZoomIn => "preview.zoom_in",
            Self::PreviewZoomOut => "preview.zoom_out",
            Self::PreviewZoomReset => "preview.zoom_reset",
            Self::Minimize => "window.minimize",
            Self::ToggleFullscreen => "window.toggle_fullscreen",
            Self::CloseWindow => "window.close",
            Self::CloseTab => "file.close_tab",
            Self::NextTab => "tabs.next",
            Self::PreviousTab => "tabs.previous",
            Self::CaptureUi => "developer.capture_ui",
            Self::KeyboardShortcuts => "application.shortcuts",
            Self::ToggleTexMode => "editor.toggle_tex_mode",
            Self::UseTabForPreview => "tabs.use_for_preview",
            Self::ToggleFold => "editor.toggle_fold",
            Self::CollapseAll => "editor.collapse_all",
            Self::ExpandAll => "editor.expand_all",
            Self::FindNext => "edit.find_next",
            Self::FindPrevious => "edit.find_previous",
            Self::ReplaceOne => "edit.replace_one",
            Self::ReplaceAll => "edit.replace_all",
            Self::ToggleFindCase => "edit.find_case",
            Self::ToggleFindRegex => "edit.find_regex",
            Self::PreviewPreviousPage => "preview.previous_page",
            Self::PreviewNextPage => "preview.next_page",
            Self::PreviewFitWidth => "preview.fit_width",
            Self::ExplorerSearch => "workspace.search",
            Self::FocusEditor => "view.focus_editor",
            Self::ToggleVimMode => "editor.toggle_vim_mode",
            Self::RefreshWorkspace => "workspace.refresh",
            Self::StatusHistory => "view.status_history",
            Self::ToggleLineWrap => "editor.line_wrap",
            Self::ToggleLineNumbers => "editor.line_numbers",
            Self::ToggleStickyContext => "editor.sticky_context",
            Self::UiScaleReset => "window.interface_scale_reset",
            Self::WindowColor => "window.color",
            Self::WindowTheme => "window.theme",
            Self::FileMenu => "menu.file",
            Self::EditMenu => "menu.edit",
            Self::ViewMenu => "menu.view",
            Self::AcceptDialog => "dialog.accept",
            Self::CancelDialog => "dialog.cancel",
            Self::BackDialog => "dialog.back",
            Self::QuickFixRule(rule) => quick_fix_rule(rule).0,
            Self::QuickFixOption(slot) => QuickFixSlot::OPTIONS[slot as usize].0,
            Self::QuickFixMath => "quick_fix.open_math",
            Self::QuickFixMathOption(slot) => QuickFixSlot::MATH_OPTIONS[slot as usize].0,
        }
    }

    pub(crate) fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.id() == id)
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Settings => "Settings",
            Self::Help => "Help & Tips",
            Self::CommandPalette => "Command palette",
            Self::New => "New document",
            Self::NewWindow => "New window",
            Self::NewFromTemplate => "New from template",
            Self::MakeDemoFile => "Make demo file",
            Self::ComfyPreview => "Toggle comfy preview",
            Self::Open => "Open",
            Self::OpenInNewWindow => "Open in new window",
            Self::ChangeWorkspaceRoot => "Change workspace root",
            Self::Overleaf => "Connect to Overleaf…",
            Self::Save => "Save",
            Self::SaveAs => "Save as",
            Self::RevertTo => "Revert to…",
            Self::Rename => "Rename file",
            Self::Packages => "Typst packages",
            Self::Git => "Git",
            Self::StageHunk => "Stage hunk",
            Self::UnstageHunk => "Unstage hunk",
            Self::RevertHunk => "Revert hunk",
            Self::PreviousHunk => "Previous hunk",
            Self::NextHunk => "Next hunk",
            Self::ExportPdf => "Export PDF",
            Self::PrintPdf => "Print PDF",
            Self::Undo => "Undo",
            Self::Redo => "Redo",
            Self::RedoAlternate => "Redo alternate branch",
            Self::Cut => "Cut",
            Self::Copy => "Copy",
            Self::Paste => "Paste",
            Self::SelectAll => "Select all",
            Self::ToggleComment => "Toggle comment",
            Self::NewTable => "New table",
            Self::EditTable => "Edit table at cursor",
            Self::LatexDiff => "Create LaTeX Diff…",
            Self::TexDocumentation => "TeXdoc · Package documentation…",
            Self::ImportCitation => "Import citation…",
            Self::CommentUnusedTexLabels => "Comment out unused labels…",
            Self::UnnumberUnusedTexEquations => "Unnumber unused equations…",
            Self::AddMissingTexLabels => "Add missing labels in this file…",
            Self::Find => "Find",
            Self::FindReplace => "Find and replace",
            Self::Format => "Format document",
            Self::FormatTexCodeBlock => "Format TeX code block",
            Self::Autofix => "Autofix Document",
            Self::TexQuickFix => "TeX Quick Fix",
            Self::SyncPreview => "Reveal in preview",
            Self::Panel => "Panel",
            Self::MaximizePanel => "Maximize/Restore Panel",
            Self::Terminal => "Terminal",
            Self::Explorer => "Explorer",
            Self::UndoHistory => "Undo History",
            Self::CompareUndoVersions => "Compare Undo Versions",
            Self::Code => "Code view",
            Self::Split => "Split view",
            Self::Preview => "Preview view",
            Self::Compile => "Compile PDF",
            Self::ToggleCompilation => "Pause or resume automatic preview updates",
            Self::Complete => "Show completions",
            Self::PointerTooltip => "Toggle tooltip under mouse",
            Self::CaretTooltip => "Toggle tooltip at caret",
            Self::UiScaleIn => "Increase interface scale",
            Self::UiScaleOut => "Decrease interface scale",
            Self::PreviewZoomIn => "Zoom preview in",
            Self::PreviewZoomOut => "Zoom preview out",
            Self::PreviewZoomReset => "Reset preview zoom",
            Self::Minimize => "Minimize window",
            Self::ToggleFullscreen => "Toggle full screen",
            Self::CloseWindow => "Close window",
            Self::CloseTab => "Close tab",
            Self::NextTab => "Next tab",
            Self::PreviousTab => "Previous tab",
            Self::CaptureUi => "Capture application UI",
            Self::KeyboardShortcuts => "Keyboard shortcuts",
            Self::ToggleTexMode => "Toggle miTeX notation",
            Self::UseTabForPreview => "Use active tab for preview",
            Self::ToggleFold => "Toggle fold at caret",
            Self::CollapseAll => "Collapse all folds",
            Self::ExpandAll => "Expand all folds",
            Self::FindNext => "Next match",
            Self::FindPrevious => "Previous match",
            Self::ReplaceOne => "Replace current match",
            Self::ReplaceAll => "Replace all matches",
            Self::ToggleFindCase => "Toggle case-sensitive search",
            Self::ToggleFindRegex => "Toggle regular expressions",
            Self::PreviewPreviousPage => "Previous preview page",
            Self::PreviewNextPage => "Next preview page",
            Self::PreviewFitWidth => "Toggle fit preview width",
            Self::ExplorerSearch => "Search Explorer",
            Self::FocusEditor => "Focus Editor",
            Self::ToggleVimMode => "Toggle Vim Mode",
            Self::RefreshWorkspace => "Refresh workspace",
            Self::StatusHistory => "Status history",
            Self::ToggleLineWrap => "Toggle line wrapping",
            Self::ToggleLineNumbers => "Toggle line numbers",
            Self::ToggleStickyContext => "Toggle sticky context",
            Self::UiScaleReset => "Reset interface scale",
            Self::WindowColor => "Window color",
            Self::WindowTheme => "Window Theme…",
            Self::FileMenu => "File menu",
            Self::EditMenu => "Edit menu",
            Self::ViewMenu => "View menu",
            Self::AcceptDialog => "Accept dialog or review",
            Self::CancelDialog => "Cancel dialog or review",
            Self::BackDialog => "Back in dialog",
            Self::QuickFixRule(rule) => rule.label(),
            Self::QuickFixOption(slot) => QuickFixSlot::OPTIONS[slot as usize].1,
            Self::QuickFixMath => "Open math conversion submenu",
            Self::QuickFixMathOption(slot) => QuickFixSlot::MATH_OPTIONS[slot as usize].1,
        }
    }

    pub(crate) const fn group(self) -> &'static str {
        match self {
            Self::Settings | Self::Help | Self::CommandPalette => "Application",
            Self::CloseTab | Self::NextTab | Self::PreviousTab => "Tabs",
            Self::StageHunk
            | Self::UnstageHunk
            | Self::RevertHunk
            | Self::PreviousHunk
            | Self::NextHunk => "Git",
            Self::New
            | Self::NewWindow
            | Self::NewFromTemplate
            | Self::MakeDemoFile
            | Self::Open
            | Self::OpenInNewWindow
            | Self::ChangeWorkspaceRoot
            | Self::Overleaf
            | Self::Save
            | Self::SaveAs
            | Self::RevertTo
            | Self::Rename
            | Self::ExportPdf
            | Self::PrintPdf
            | Self::LatexDiff
            | Self::TexDocumentation
            | Self::ImportCitation
            | Self::CommentUnusedTexLabels
            | Self::UnnumberUnusedTexEquations
            | Self::AddMissingTexLabels => "File",
            Self::Undo
            | Self::Redo
            | Self::RedoAlternate
            | Self::Cut
            | Self::Copy
            | Self::Paste
            | Self::SelectAll
            | Self::ToggleComment
            | Self::NewTable
            | Self::ComfyPreview
            | Self::EditTable
            | Self::Find
            | Self::FindReplace
            | Self::Format
            | Self::FormatTexCodeBlock
            | Self::Autofix
            | Self::TexQuickFix
            | Self::Complete => "Editor",
            Self::SyncPreview
            | Self::PreviewZoomIn
            | Self::PreviewZoomOut
            | Self::PreviewZoomReset => "Preview",
            Self::Compile | Self::ToggleCompilation => "Build",
            Self::Packages
            | Self::Git
            | Self::Panel
            | Self::MaximizePanel
            | Self::Terminal
            | Self::Explorer
            | Self::UndoHistory
            | Self::CompareUndoVersions
            | Self::Code
            | Self::Split
            | Self::Preview
            | Self::PointerTooltip
            | Self::CaretTooltip
            | Self::UiScaleIn
            | Self::UiScaleOut
            | Self::Minimize
            | Self::ToggleFullscreen
            | Self::CloseWindow => "Window",
            Self::CaptureUi => "Developer",
            Self::KeyboardShortcuts => "Application",
            Self::ToggleTexMode => "Editor",
            Self::UseTabForPreview => "Tabs",
            Self::ToggleFold => "Editor",
            Self::CollapseAll => "Editor",
            Self::ExpandAll => "Editor",
            Self::FindNext => "Editor",
            Self::FindPrevious => "Editor",
            Self::ReplaceOne => "Editor",
            Self::ReplaceAll => "Editor",
            Self::ToggleFindCase => "Editor",
            Self::ToggleFindRegex => "Editor",
            Self::PreviewPreviousPage => "Preview",
            Self::PreviewNextPage => "Preview",
            Self::PreviewFitWidth => "Preview",
            Self::ExplorerSearch => "Window",
            Self::FocusEditor => "Window",
            Self::ToggleVimMode => "Editing",
            Self::RefreshWorkspace => "Window",
            Self::StatusHistory => "Window",
            Self::ToggleLineWrap => "Editor",
            Self::ToggleLineNumbers => "Editor",
            Self::ToggleStickyContext => "Editor",
            Self::UiScaleReset => "Window",
            Self::WindowColor => "Window",
            Self::WindowTheme => "Window",
            Self::FileMenu => "Window",
            Self::EditMenu => "Window",
            Self::ViewMenu => "Window",
            Self::AcceptDialog | Self::CancelDialog | Self::BackDialog => "Dialogs",
            Self::QuickFixRule(_)
            | Self::QuickFixOption(_)
            | Self::QuickFixMath
            | Self::QuickFixMathOption(_) => "TeX Quick Fix",
        }
    }
}

/// The shortcut convention to use when resolving defaults and display names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShortcutPlatform {
    MacOs,
    Other,
}

impl ShortcutPlatform {
    pub(crate) const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Other
        }
    }
}

/// A platform-independent chord. `primary` means Command on macOS and Control
/// elsewhere; `control` always means the physical Control modifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ShortcutChord {
    key: egui::Key,
    primary: bool,
    control: bool,
    shift: bool,
    alt: bool,
}

impl ShortcutChord {
    pub(crate) const fn key_only(key: egui::Key) -> Self {
        Self {
            key,
            primary: false,
            control: false,
            shift: false,
            alt: false,
        }
    }

    pub(crate) const fn primary(key: egui::Key) -> Self {
        Self {
            key,
            primary: true,
            control: false,
            shift: false,
            alt: false,
        }
    }

    const fn control(key: egui::Key) -> Self {
        Self {
            key,
            primary: false,
            control: true,
            shift: false,
            alt: false,
        }
    }

    const fn shift(mut self) -> Self {
        self.shift = true;
        self
    }

    const fn alt(mut self) -> Self {
        self.alt = true;
        self
    }

    #[cfg(test)]
    pub(crate) fn parse(value: &str) -> Result<Self, ShortcutParseError> {
        Self::parse_for(ShortcutAction::Settings, value)
    }

    pub(crate) fn parse_for(
        action: ShortcutAction,
        value: &str,
    ) -> Result<Self, ShortcutParseError> {
        let mut primary = false;
        let mut control = false;
        let mut shift = false;
        let mut alt = false;
        let mut key = None;

        for raw_part in value.split('+') {
            let part = raw_part.trim();
            if part.is_empty() {
                return Err(ShortcutParseError::EmptyPart);
            }
            if part.eq_ignore_ascii_case("primary")
                || part.eq_ignore_ascii_case("command")
                || part.eq_ignore_ascii_case("cmd")
            {
                set_modifier(&mut primary, "Primary")?;
            } else if part.eq_ignore_ascii_case("control") || part.eq_ignore_ascii_case("ctrl") {
                set_modifier(&mut control, "Control")?;
            } else if part.eq_ignore_ascii_case("shift") {
                set_modifier(&mut shift, "Shift")?;
            } else if part.eq_ignore_ascii_case("alt") || part.eq_ignore_ascii_case("option") {
                set_modifier(&mut alt, "Alt")?;
            } else {
                let parsed = parse_key(part)
                    .filter(|key| supported_key(*key))
                    .ok_or_else(|| ShortcutParseError::UnsupportedKey(part.to_owned()))?;
                if key.replace(parsed).is_some() {
                    return Err(ShortcutParseError::MultipleKeys);
                }
            }
        }

        let key = key.ok_or(ShortcutParseError::MissingKey)?;
        if !action.is_contextual() {
            validate_modifier_requirement(key, primary, control, alt)?;
        }
        Ok(Self {
            key,
            primary,
            control,
            shift,
            alt,
        })
    }

    /// Convert a captured egui chord into the portable representation used by
    /// settings. On non-macOS platforms egui marks Control as both the physical
    /// Control key and the logical primary command modifier.
    #[cfg(test)]
    pub(crate) fn from_egui(
        shortcut: KeyboardShortcut,
        platform: ShortcutPlatform,
    ) -> Result<Self, ShortcutParseError> {
        Self::from_egui_for(ShortcutAction::Settings, shortcut, platform)
    }

    pub(crate) fn from_egui_for(
        action: ShortcutAction,
        shortcut: KeyboardShortcut,
        platform: ShortcutPlatform,
    ) -> Result<Self, ShortcutParseError> {
        if !supported_key(shortcut.logical_key) {
            return Err(ShortcutParseError::UnsupportedKey(
                shortcut.logical_key.name().to_owned(),
            ));
        }
        let primary = shortcut.modifiers.command;
        let control = shortcut.modifiers.ctrl
            && (platform == ShortcutPlatform::MacOs || !shortcut.modifiers.command);
        if !action.is_contextual() {
            validate_modifier_requirement(
                shortcut.logical_key,
                primary,
                control,
                shortcut.modifiers.alt,
            )?;
        }
        Ok(Self {
            key: shortcut.logical_key,
            primary,
            control,
            shift: shortcut.modifiers.shift,
            alt: shortcut.modifiers.alt,
        })
    }

    #[cfg(test)]
    pub(crate) const fn key(self) -> egui::Key {
        self.key
    }

    #[cfg(target_os = "macos")]
    pub(crate) const fn primary_modifier(self) -> bool {
        self.primary
    }

    #[cfg(target_os = "macos")]
    pub(crate) const fn control_modifier(self) -> bool {
        self.control
    }

    #[cfg(target_os = "macos")]
    pub(crate) const fn shift_modifier(self) -> bool {
        self.shift
    }

    #[cfg(target_os = "macos")]
    pub(crate) const fn alt_modifier(self) -> bool {
        self.alt
    }

    pub(crate) fn egui(self) -> KeyboardShortcut {
        let mut modifiers = Modifiers::NONE;
        if self.primary {
            modifiers |= Modifiers::COMMAND;
        }
        if self.control {
            modifiers |= Modifiers::CTRL;
        }
        if self.shift {
            modifiers |= Modifiers::SHIFT;
        }
        if self.alt {
            modifiers |= Modifiers::ALT;
        }
        KeyboardShortcut::new(modifiers, self.key)
    }

    pub(crate) fn specificity(self) -> u8 {
        u8::from(self.primary) + u8::from(self.control) + u8::from(self.shift) + u8::from(self.alt)
    }

    /// Canonical, platform-independent form used in persisted settings.
    pub(crate) fn config_string(self) -> String {
        let mut parts = Vec::with_capacity(5);
        if self.primary {
            parts.push("Primary");
        }
        if self.control {
            parts.push("Control");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        parts.push(config_key_name(self.key));
        parts.join("+")
    }

    /// Human-readable form for settings controls outside an egui context.
    pub(crate) fn display(self, platform: ShortcutPlatform) -> String {
        let mut parts = Vec::with_capacity(5);
        if self.primary {
            parts.push(match platform {
                ShortcutPlatform::MacOs => "Cmd",
                ShortcutPlatform::Other => "Ctrl",
            });
        }
        if self.control && !(self.primary && platform == ShortcutPlatform::Other) {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push(match platform {
                ShortcutPlatform::MacOs => "Option",
                ShortcutPlatform::Other => "Alt",
            });
        }
        if self.shift {
            parts.push("Shift");
        }
        parts.push(display_key_name(self.key));
        parts.join("+")
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn appkit_key_equivalent(self) -> String {
        let key = self.key;
        if (egui::Key::A..=egui::Key::Z).contains(&key) {
            return key.name().to_ascii_lowercase();
        }
        if (egui::Key::Num0..=egui::Key::Num9).contains(&key) {
            return key.name().to_owned();
        }
        if (egui::Key::F1..=egui::Key::F35).contains(&key) {
            let number = key.name()[1..]
                .parse::<u32>()
                .expect("egui function-key names contain a number");
            return char::from_u32(0xF704 + number - 1)
                .expect("AppKit function-key code points are valid")
                .to_string();
        }
        match key {
            egui::Key::ArrowUp => "\u{F700}",
            egui::Key::ArrowDown => "\u{F701}",
            egui::Key::ArrowLeft => "\u{F702}",
            egui::Key::ArrowRight => "\u{F703}",
            egui::Key::Escape => "\u{1b}",
            egui::Key::Tab => "\t",
            egui::Key::Backspace => "\u{8}",
            egui::Key::Enter => "\r",
            egui::Key::Space => " ",
            egui::Key::Insert => "\u{F727}",
            egui::Key::Delete => "\u{F728}",
            egui::Key::Home => "\u{F729}",
            egui::Key::End => "\u{F72B}",
            egui::Key::PageUp => "\u{F72C}",
            egui::Key::PageDown => "\u{F72D}",
            egui::Key::Comma => ",",
            egui::Key::Backslash => "\\",
            egui::Key::Slash => "/",
            egui::Key::OpenBracket => "[",
            egui::Key::CloseBracket => "]",
            egui::Key::Backtick => "`",
            egui::Key::Plus => "+",
            egui::Key::Minus => "-",
            egui::Key::Period => ".",
            egui::Key::Equals => "=",
            egui::Key::Semicolon => ";",
            egui::Key::Quote => "'",
            _ => unreachable!("shortcut parsing rejects keys without AppKit equivalents"),
        }
        .to_owned()
    }

    fn collision_key(self, platform: ShortcutPlatform) -> PhysicalChord {
        PhysicalChord {
            key: self.key,
            command: self.primary && platform == ShortcutPlatform::MacOs,
            control: self.control || (self.primary && platform == ShortcutPlatform::Other),
            shift: self.shift,
            alt: self.alt,
        }
    }

    pub(crate) fn matches_exact(
        self,
        key: egui::Key,
        modifiers: Modifiers,
        platform: ShortcutPlatform,
    ) -> bool {
        self.collision_key(platform)
            == PhysicalChord {
                key,
                command: platform == ShortcutPlatform::MacOs
                    && (modifiers.mac_cmd || modifiers.command),
                control: modifiers.ctrl
                    || (platform == ShortcutPlatform::Other && modifiers.command),
                shift: modifiers.shift,
                alt: modifiers.alt,
            }
    }
}

fn validate_modifier_requirement(
    key: egui::Key,
    primary: bool,
    control: bool,
    alt: bool,
) -> Result<(), ShortcutParseError> {
    if !primary && !control && !alt && !(egui::Key::F1..=egui::Key::F35).contains(&key) {
        Err(ShortcutParseError::ModifierRequired)
    } else {
        Ok(())
    }
}

fn set_modifier(slot: &mut bool, name: &'static str) -> Result<(), ShortcutParseError> {
    if std::mem::replace(slot, true) {
        Err(ShortcutParseError::DuplicateModifier(name))
    } else {
        Ok(())
    }
}

fn parse_key(value: &str) -> Option<egui::Key> {
    egui::Key::from_name(value).or_else(|| {
        egui::Key::ALL
            .iter()
            .copied()
            .find(|key| key.name().eq_ignore_ascii_case(value))
    })
}

fn supported_key(key: egui::Key) -> bool {
    (egui::Key::A..=egui::Key::Z).contains(&key)
        || (egui::Key::Num0..=egui::Key::Num9).contains(&key)
        || (egui::Key::F1..=egui::Key::F35).contains(&key)
        || matches!(
            key,
            egui::Key::ArrowDown
                | egui::Key::ArrowLeft
                | egui::Key::ArrowRight
                | egui::Key::ArrowUp
                | egui::Key::Escape
                | egui::Key::Tab
                | egui::Key::Backspace
                | egui::Key::Enter
                | egui::Key::Space
                | egui::Key::Insert
                | egui::Key::Delete
                | egui::Key::Home
                | egui::Key::End
                | egui::Key::PageUp
                | egui::Key::PageDown
                | egui::Key::Comma
                | egui::Key::Backslash
                | egui::Key::Slash
                | egui::Key::OpenBracket
                | egui::Key::CloseBracket
                | egui::Key::Backtick
                | egui::Key::Plus
                | egui::Key::Minus
                | egui::Key::Period
                | egui::Key::Equals
                | egui::Key::Semicolon
                | egui::Key::Quote
        )
}

fn config_key_name(key: egui::Key) -> &'static str {
    key.name()
}

fn display_key_name(key: egui::Key) -> &'static str {
    match key {
        egui::Key::Comma => ",",
        egui::Key::Backslash => "\\",
        egui::Key::Slash => "/",
        egui::Key::OpenBracket => "[",
        egui::Key::CloseBracket => "]",
        egui::Key::Backtick => "`",
        egui::Key::Minus => "-",
        egui::Key::Period => ".",
        egui::Key::Equals => "=",
        egui::Key::Semicolon => ";",
        egui::Key::Quote => "'",
        _ => key.name(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShortcutParseError {
    EmptyPart,
    MissingKey,
    MultipleKeys,
    DuplicateModifier(&'static str),
    UnsupportedKey(String),
    ModifierRequired,
}

impl fmt::Display for ShortcutParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPart => formatter.write_str("shortcut contains an empty component"),
            Self::MissingKey => formatter.write_str("shortcut does not contain a key"),
            Self::MultipleKeys => formatter.write_str("shortcut contains more than one key"),
            Self::DuplicateModifier(modifier) => {
                write!(formatter, "shortcut repeats the {modifier} modifier")
            }
            Self::UnsupportedKey(key) => write!(formatter, "unsupported shortcut key {key:?}"),
            Self::ModifierRequired => formatter.write_str(
                "shortcuts need Command, Control, or Alt unless they use a function key",
            ),
        }
    }
}

impl std::error::Error for ShortcutParseError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct PhysicalChord {
    key: egui::Key,
    command: bool,
    control: bool,
    shift: bool,
    alt: bool,
}

/// Raw persisted overrides. Invalid or unknown entries are discarded by
/// [`Self::normalize`] without invalidating unrelated application settings.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub(crate) struct ShortcutOverrides {
    entries: BTreeMap<String, Option<String>>,
}

impl<'de> Deserialize<'de> for ShortcutOverrides {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = BTreeMap::<String, serde_json::Value>::deserialize(deserializer)?;
        let entries = raw
            .into_iter()
            .filter_map(|(id, value)| match value {
                serde_json::Value::Null => Some((id, None)),
                serde_json::Value::String(value) => Some((id, Some(value))),
                _ => None,
            })
            .collect();
        Ok(Self { entries })
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShortcutNormalization {
    pub(crate) unknown_actions: usize,
    pub(crate) invalid_bindings: usize,
}

impl ShortcutOverrides {
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `None` means the action follows its platform default; `Some(None)` is
    /// an explicit disabled binding.
    pub(crate) fn get(&self, action: ShortcutAction) -> Option<Option<ShortcutChord>> {
        let value = self.entries.get(action.id())?;
        match value {
            None => Some(None),
            Some(value) => ShortcutChord::parse_for(action, value).ok().map(Some),
        }
    }

    /// Canonicalize valid IDs/chords and discard corrupt entries.
    pub(crate) fn normalize(&mut self) -> ShortcutNormalization {
        let mut report = ShortcutNormalization::default();
        let raw = std::mem::take(&mut self.entries);
        for (id, value) in raw {
            let Some(action) = ShortcutAction::from_id(&id) else {
                report.unknown_actions += 1;
                continue;
            };
            let value = match value {
                None => None,
                Some(value) => match ShortcutChord::parse_for(action, &value) {
                    Ok(chord) => Some(chord.config_string()),
                    Err(_) => {
                        report.invalid_bindings += 1;
                        continue;
                    }
                },
            };
            self.entries.insert(action.id().to_owned(), value);
        }
        report
    }

    pub(crate) fn set(&mut self, action: ShortcutAction, chord: Option<ShortcutChord>) {
        self.entries.insert(
            action.id().to_owned(),
            chord.map(ShortcutChord::config_string),
        );
    }

    /// Assign a chord and deterministically disable the currently effective
    /// action it displaces. The newly assigned action always wins.
    pub(crate) fn assign(
        &mut self,
        action: ShortcutAction,
        chord: ShortcutChord,
        platform: ShortcutPlatform,
    ) -> Option<ShortcutAction> {
        let physical = chord.collision_key(platform);
        let displaced = ShortcutBindings::from_overrides(platform, self)
            .iter()
            .find_map(|(candidate, binding)| {
                (candidate != action
                    && action.overlaps(candidate)
                    && binding.is_some_and(|binding| binding.collision_key(platform) == physical))
                .then_some(candidate)
            });
        // Persisted settings may contain several explicit owners for the same
        // physical chord. Only one is effective, but leaving the hidden owners
        // intact could make one of them beat this new assignment after the
        // visible winner is disabled. Clear every owner so the action selected
        // by the user is guaranteed to win.
        let colliding = ShortcutAction::ALL
            .into_iter()
            .filter(|&candidate| candidate != action && action.overlaps(candidate))
            .filter(|&candidate| {
                let binding = match self.get(candidate) {
                    Some(binding) => binding,
                    None => default_binding(candidate, platform),
                };
                binding.is_some_and(|binding| binding.collision_key(platform) == physical)
            })
            .collect::<Vec<_>>();
        for candidate in colliding {
            self.set(candidate, None);
        }
        self.set(action, Some(chord));
        displaced
    }

    pub(crate) fn set_quick_fix_key(&mut self, action: ShortcutAction, key: Option<ShortcutChord>) {
        let Some(key) = key else {
            self.set(action, None);
            return;
        };
        let old = ShortcutBindings::current(self).binding(action);
        if let Some(other) = self.assign(action, key, ShortcutPlatform::current()) {
            self.set(other, old);
        }
    }

    pub(crate) fn reset(&mut self, action: ShortcutAction) {
        self.entries.remove(action.id());
    }

    pub(crate) fn reset_all(&mut self) {
        self.entries.clear();
    }

    fn parsed(&self) -> BTreeMap<ShortcutAction, Option<ShortcutChord>> {
        let mut parsed = BTreeMap::new();
        for (id, value) in &self.entries {
            let Some(action) = ShortcutAction::from_id(id) else {
                continue;
            };
            if let Ok(value) = value
                .as_deref()
                .map(|value| ShortcutChord::parse_for(action, value))
                .transpose()
            {
                parsed.insert(action, value);
            }
        }
        parsed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShortcutConflict {
    pub(crate) winner: ShortcutAction,
    pub(crate) unbound: ShortcutAction,
    pub(crate) chord: ShortcutChord,
}

/// Complete, validated bindings for one platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShortcutBindings {
    platform: ShortcutPlatform,
    bindings: BTreeMap<ShortcutAction, Option<ShortcutChord>>,
    conflicts: Vec<ShortcutConflict>,
}

impl ShortcutBindings {
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn current_defaults() -> Self {
        Self::defaults(ShortcutPlatform::current())
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn defaults(platform: ShortcutPlatform) -> Self {
        Self::from_overrides(platform, &ShortcutOverrides::default())
    }

    pub(crate) fn current(overrides: &ShortcutOverrides) -> Self {
        Self::from_overrides(ShortcutPlatform::current(), overrides)
    }

    pub(crate) fn from_overrides(
        platform: ShortcutPlatform,
        overrides: &ShortcutOverrides,
    ) -> Self {
        let overrides = overrides.parsed();
        let mut bindings = BTreeMap::new();
        let mut claimed = BTreeMap::<PhysicalChord, [Option<ShortcutAction>; 4]>::new();
        let mut claim = |action: ShortcutAction, chord: ShortcutChord| {
            let owners = claimed.entry(chord.collision_key(platform)).or_default();
            if let Some(winner) = owners
                .iter()
                .flatten()
                .copied()
                .find(|&winner| action.overlaps(winner))
            {
                Some(ShortcutConflict {
                    winner,
                    unbound: action,
                    chord,
                })
            } else {
                owners[action.scope() as usize] = Some(action);
                None
            }
        };
        let mut conflicts = Vec::new();

        // Explicit choices claim chords before defaults. Conflicts between two
        // persisted choices are resolved by stable `ShortcutAction::ALL` order.
        for action in ShortcutAction::ALL {
            let Some(binding) = overrides.get(&action) else {
                continue;
            };
            let accepted = binding.and_then(|chord| {
                if let Some(conflict) = claim(action, chord) {
                    conflicts.push(conflict);
                    None
                } else {
                    Some(chord)
                }
            });
            bindings.insert(action, accepted);
        }

        for action in ShortcutAction::ALL {
            if overrides.contains_key(&action) {
                continue;
            }
            let Some(chord) = default_binding(action, platform) else {
                bindings.insert(action, None);
                continue;
            };
            if let Some(conflict) = claim(action, chord) {
                conflicts.push(conflict);
                bindings.insert(action, None);
            } else {
                bindings.insert(action, Some(chord));
            }
        }

        debug_assert_eq!(bindings.len(), ShortcutAction::ALL.len());
        Self {
            platform,
            bindings,
            conflicts,
        }
    }

    pub(crate) fn binding(&self, action: ShortcutAction) -> Option<ShortcutChord> {
        self.bindings.get(&action).copied().flatten()
    }

    pub(crate) fn egui(&self, action: ShortcutAction) -> Option<KeyboardShortcut> {
        self.binding(action).map(ShortcutChord::egui)
    }

    pub(crate) fn matches_exact(
        &self,
        action: ShortcutAction,
        key: egui::Key,
        modifiers: Modifiers,
    ) -> bool {
        self.binding(action)
            .is_some_and(|chord| chord.matches_exact(key, modifiers, self.platform))
    }

    /// Resolve the action which owns a concrete key press using the same
    /// most-specific-first rule as the runtime shortcut router. This is also
    /// used to recover Copy/Cut/Paste key presses that egui-winit translates
    /// into semantic events before application routing sees them.
    pub(crate) fn action_for_key_event(
        &self,
        key: egui::Key,
        modifiers: Modifiers,
    ) -> Option<ShortcutAction> {
        for specificity in (0..=4).rev() {
            for action in ShortcutAction::APPLICATION {
                let Some(chord) = self.binding(action) else {
                    continue;
                };
                if chord.key == key
                    && chord.specificity() == specificity
                    && modifiers.matches_logically(chord.egui().modifiers)
                {
                    return Some(action);
                }
            }
        }
        None
    }

    pub(crate) fn display(&self, action: ShortcutAction) -> Option<String> {
        self.binding(action)
            .map(|binding| binding.display(self.platform))
    }

    pub(crate) fn iter(
        &self,
    ) -> impl Iterator<Item = (ShortcutAction, Option<ShortcutChord>)> + '_ {
        ShortcutAction::ALL
            .into_iter()
            .map(|action| (action, self.binding(action)))
    }

    pub(crate) fn conflicts(&self) -> &[ShortcutConflict] {
        &self.conflicts
    }
}

/// Consume the most-specific effective shortcut across every application
/// action. Callers can restrict the actions that are meaningful at a given
/// point while a final unrestricted pass prevents an application binding
/// from leaking through to a focused widget as a different built-in command.
pub(crate) fn consume_shortcut_action(
    input: &mut egui::InputState,
    bindings: &ShortcutBindings,
    accepts: impl Fn(ShortcutAction) -> bool,
) -> Option<ShortcutAction> {
    for specificity in (0..=4).rev() {
        for action in ShortcutAction::APPLICATION {
            let Some(chord) = bindings.binding(action) else {
                continue;
            };
            if chord.specificity() == specificity
                && accepts(action)
                && input.consume_shortcut(&chord.egui())
            {
                return Some(action);
            }
        }
    }
    None
}

/// Leave plain Return with a focused button, picker, or text field.
pub(crate) fn focused_widget_owns_dialog_return(
    context: &egui::Context,
    bindings: &ShortcutBindings,
) -> bool {
    context.egui_wants_keyboard_input()
        && bindings.matches_exact(
            ShortcutAction::AcceptDialog,
            egui::Key::Enter,
            Modifiers::NONE,
        )
}

/// Consume a dialog binding before widgets handle the same event. Ignore held
/// keys and give Cancel priority if multiple dialog keys arrive together.
pub(crate) fn consume_dialog_action(
    input: &mut egui::InputState,
    bindings: &ShortcutBindings,
    accepts: impl Fn(ShortcutAction) -> bool,
) -> Option<ShortcutAction> {
    let mut selected = None;
    let mut discard_next_text = false;
    input.events.retain(|event| {
        if std::mem::take(&mut discard_next_text) && matches!(event, egui::Event::Text(_)) {
            return false;
        }
        let egui::Event::Key {
            key,
            modifiers,
            pressed: true,
            repeat,
            ..
        } = event
        else {
            return true;
        };
        let Some(index) = ShortcutAction::DIALOG
            .into_iter()
            .position(|action| accepts(action) && bindings.matches_exact(action, *key, *modifiers))
        else {
            return true;
        };
        discard_next_text = true;
        if !repeat {
            selected = Some(selected.map_or(index, |previous: usize| previous.min(index)));
        }
        false
    });
    selected.map(|index| ShortcutAction::DIALOG[index])
}

fn default_binding(action: ShortcutAction, platform: ShortcutPlatform) -> Option<ShortcutChord> {
    use ShortcutAction as Action;
    use egui::Key;

    Some(match action {
        Action::Settings => ShortcutChord::primary(Key::Comma),
        Action::Help => return None,
        Action::CommandPalette => ShortcutChord::primary(Key::P).shift(),
        Action::New => ShortcutChord::primary(Key::N),
        Action::NewWindow => ShortcutChord::primary(Key::N).shift(),
        Action::Open => ShortcutChord::primary(Key::O),
        Action::OpenInNewWindow => ShortcutChord::primary(Key::O).alt(),
        Action::ChangeWorkspaceRoot => ShortcutChord::primary(Key::O).shift(),
        Action::Save => ShortcutChord::primary(Key::S),
        Action::SaveAs => ShortcutChord::primary(Key::S).shift(),
        Action::Rename => ShortcutChord::key_only(Key::F2),
        Action::Packages => ShortcutChord::primary(Key::P).alt().shift(),
        Action::Git => ShortcutChord::primary(Key::G).alt(),
        Action::StageHunk => ShortcutChord::primary(Key::S).alt(),
        Action::UnstageHunk => ShortcutChord::primary(Key::U).alt(),
        Action::RevertHunk => ShortcutChord::primary(Key::R).alt(),
        Action::PreviousHunk => ShortcutChord::primary(Key::ArrowUp).alt(),
        Action::NextHunk => ShortcutChord::primary(Key::ArrowDown).alt(),
        Action::ExportPdf => ShortcutChord::primary(Key::E).shift(),
        Action::PrintPdf => ShortcutChord::primary(Key::P),
        Action::Undo => ShortcutChord::primary(Key::Z),
        Action::RedoAlternate | Action::FormatTexCodeBlock => return None,
        Action::Redo => ShortcutChord::primary(Key::Z).shift(),
        Action::Cut => ShortcutChord::primary(Key::X),
        Action::Copy => ShortcutChord::primary(Key::C),
        Action::Paste => ShortcutChord::primary(Key::V),
        Action::SelectAll => ShortcutChord::primary(Key::A),
        Action::ToggleComment => ShortcutChord::primary(Key::Slash),
        Action::NewTable
        | Action::EditTable
        | Action::LatexDiff
        | Action::TexDocumentation
        | Action::ImportCitation
        | Action::CommentUnusedTexLabels
        | Action::UnnumberUnusedTexEquations
        | Action::AddMissingTexLabels
        | Action::Overleaf
        | Action::RevertTo
        | Action::NewFromTemplate
        | Action::MakeDemoFile
        | Action::ComfyPreview
        | Action::UndoHistory
        | Action::CompareUndoVersions => {
            return None;
        }
        Action::Find => ShortcutChord::primary(Key::F),
        Action::FindReplace if platform == ShortcutPlatform::MacOs => {
            ShortcutChord::primary(Key::F).alt()
        }
        Action::FindReplace => ShortcutChord::control(Key::H),
        Action::Format => ShortcutChord {
            key: Key::F,
            primary: false,
            control: false,
            shift: true,
            alt: true,
        },
        Action::Autofix => ShortcutChord::primary(Key::F).alt().shift(),
        Action::TexQuickFix => ShortcutChord::primary(Key::Period),
        Action::SyncPreview => ShortcutChord::primary(Key::J).shift(),
        Action::Panel => ShortcutChord::primary(Key::Num5),
        Action::MaximizePanel => ShortcutChord::primary(Key::Num5).alt(),
        Action::Terminal => ShortcutChord::control(Key::Backtick),
        Action::Explorer => ShortcutChord::primary(Key::Num1),
        Action::Code => ShortcutChord::primary(Key::Num2),
        Action::Split => ShortcutChord::primary(Key::Num3),
        Action::Preview => ShortcutChord::primary(Key::Num4),
        Action::Compile => ShortcutChord::primary(Key::R),
        Action::ToggleCompilation => ShortcutChord::primary(Key::R).shift(),
        Action::Complete => ShortcutChord::control(Key::Space),
        Action::PointerTooltip => ShortcutChord::primary(Key::Space).shift(),
        Action::CaretTooltip => ShortcutChord::primary(Key::K).shift(),
        Action::UiScaleIn => ShortcutChord::primary(Key::Plus),
        Action::UiScaleOut => ShortcutChord::primary(Key::Minus),
        Action::PreviewZoomIn => ShortcutChord::primary(Key::Plus).alt(),
        Action::PreviewZoomOut => ShortcutChord::primary(Key::Minus).alt(),
        Action::PreviewZoomReset => ShortcutChord::primary(Key::Num0).alt(),
        Action::Minimize => ShortcutChord::primary(Key::M),
        Action::ToggleFullscreen if platform == ShortcutPlatform::MacOs => ShortcutChord {
            key: Key::F,
            primary: true,
            control: true,
            shift: false,
            alt: false,
        },
        Action::ToggleFullscreen => ShortcutChord::key_only(Key::F11),
        Action::CloseWindow => ShortcutChord::primary(Key::W).shift(),
        Action::CloseTab => ShortcutChord::primary(Key::W),
        Action::NextTab => ShortcutChord::control(Key::Tab),
        Action::PreviousTab => ShortcutChord::control(Key::Tab).shift(),
        Action::CaptureUi => ShortcutChord::primary(Key::F12).shift(),
        Action::KeyboardShortcuts => ShortcutChord::primary(Key::Comma).alt(),
        Action::ToggleTexMode => ShortcutChord::primary(Key::M).alt(),
        Action::UseTabForPreview => ShortcutChord::primary(Key::P).alt(),
        Action::ToggleFold => ShortcutChord::primary(Key::L).alt(),
        Action::CollapseAll => ShortcutChord::primary(Key::L).alt().shift(),
        Action::ExpandAll => ShortcutChord::primary(Key::E).alt().shift(),
        Action::FindNext => ShortcutChord::primary(Key::G),
        Action::FindPrevious => ShortcutChord::primary(Key::G).shift(),
        Action::ReplaceOne => ShortcutChord::primary(Key::Enter).alt(),
        Action::ReplaceAll => ShortcutChord::primary(Key::Enter).alt().shift(),
        Action::ToggleFindCase => ShortcutChord::primary(Key::C).alt(),
        Action::ToggleFindRegex => ShortcutChord::primary(Key::X).alt(),
        Action::PreviewPreviousPage => ShortcutChord::primary(Key::PageUp),
        Action::PreviewNextPage => ShortcutChord::primary(Key::PageDown),
        Action::PreviewFitWidth => ShortcutChord::primary(Key::W).alt(),
        Action::ExplorerSearch => ShortcutChord::primary(Key::E).alt(),
        Action::FocusEditor => ShortcutChord::key_only(Key::F6),
        Action::ToggleVimMode => return None,
        Action::RefreshWorkspace => ShortcutChord::primary(Key::R).alt().shift(),
        // macOS reserves Cmd+Option+H for the application's Hide Others command.
        Action::StatusHistory if platform == ShortcutPlatform::MacOs => {
            ShortcutChord::primary(Key::H).alt().shift()
        }
        Action::StatusHistory => ShortcutChord::primary(Key::H).alt(),
        Action::ToggleLineWrap => ShortcutChord::primary(Key::Z).alt(),
        Action::ToggleLineNumbers => ShortcutChord::primary(Key::N).alt(),
        Action::ToggleStickyContext => ShortcutChord::primary(Key::T).alt(),
        Action::UiScaleReset => ShortcutChord::primary(Key::Num0),
        Action::WindowColor => ShortcutChord::primary(Key::B).alt(),
        Action::WindowTheme => return None,
        Action::FileMenu => ShortcutChord::primary(Key::F1).alt(),
        Action::EditMenu => ShortcutChord::primary(Key::F2).alt(),
        Action::ViewMenu => ShortcutChord::primary(Key::F3).alt(),
        Action::AcceptDialog => ShortcutChord::key_only(Key::Enter),
        Action::CancelDialog => ShortcutChord::key_only(Key::Escape),
        Action::BackDialog => ShortcutChord::key_only(Key::Backspace),
        Action::QuickFixRule(rule) => ShortcutChord::key_only(quick_fix_rule(rule).1),
        Action::QuickFixOption(slot) | Action::QuickFixMathOption(slot) => {
            ShortcutChord::key_only(QuickFixSlot::KEYS[slot as usize])
        }
        Action::QuickFixMath => ShortcutChord::key_only(Key::Num0),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn action_ids_are_stable_unique_and_round_trip() {
        let ids = ShortcutAction::ALL
            .into_iter()
            .map(ShortcutAction::id)
            .collect::<BTreeSet<_>>();
        assert_eq!(ids.len(), ShortcutAction::ALL.len());
        for action in ShortcutAction::ALL {
            assert_eq!(ShortcutAction::from_id(action.id()), Some(action));
        }
        assert_eq!(ShortcutAction::from_id("file.open_recent"), None);
        assert_eq!(ShortcutAction::from_id("edit.latexdiff"), None);
    }

    #[test]
    fn quick_fix_pages_share_keys_without_claiming_editor_input() {
        let main = ShortcutAction::QuickFixOption(QuickFixSlot::One);
        let math = ShortcutAction::QuickFixMathOption(QuickFixSlot::One);
        let mut overrides = ShortcutOverrides::default();
        let chord = ShortcutChord::parse_for(main, "2").unwrap();
        assert_eq!(
            overrides.assign(main, chord, ShortcutPlatform::MacOs),
            Some(ShortcutAction::QuickFixOption(QuickFixSlot::Two))
        );
        assert_eq!(overrides.get(main), Some(Some(chord)));
        let bindings = ShortcutBindings::from_overrides(ShortcutPlatform::MacOs, &overrides);
        assert!(bindings.matches_exact(main, egui::Key::Num2, Modifiers::NONE));
        assert!(bindings.matches_exact(math, egui::Key::Num1, Modifiers::NONE));
        assert!(bindings.matches_exact(
            ShortcutAction::QuickFixMathOption(QuickFixSlot::Two),
            egui::Key::Num2,
            Modifiers::NONE
        ));
        for key in [
            egui::Key::Num2,
            egui::Key::R,
            egui::Key::Enter,
            egui::Key::Backspace,
        ] {
            assert_eq!(bindings.action_for_key_event(key, Modifiers::NONE), None);
        }
    }

    #[test]
    fn contextual_capture_accepts_escape_and_exact_matching_preserves_shift_enter() {
        let cancel = ShortcutAction::CancelDialog;
        let captured = ShortcutChord::from_egui_for(
            cancel,
            KeyboardShortcut::new(Modifiers::NONE, egui::Key::Escape),
            ShortcutPlatform::MacOs,
        )
        .unwrap();
        let mut overrides = ShortcutOverrides::default();
        overrides.set(cancel, Some(captured));
        assert_eq!(overrides.normalize().invalid_bindings, 0);
        let bindings = ShortcutBindings::from_overrides(ShortcutPlatform::MacOs, &overrides);
        assert!(bindings.matches_exact(cancel, egui::Key::Escape, Modifiers::NONE));
        assert!(!bindings.matches_exact(
            ShortcutAction::AcceptDialog,
            egui::Key::Enter,
            Modifiers::SHIFT
        ));
    }

    #[test]
    fn changing_quick_fix_numbers_swaps_cards_and_leaves_the_submenu_alone() {
        use egui::Key;
        let mut overrides = ShortcutOverrides::default();
        let define = ShortcutAction::QuickFixOption(QuickFixSlot::Three);
        let inline = ShortcutAction::QuickFixOption(QuickFixSlot::One);
        overrides.set_quick_fix_key(define, Some(ShortcutChord::key_only(Key::Num1)));
        let bindings = ShortcutBindings::current(&overrides);
        assert!(bindings.matches_exact(define, Key::Num1, Modifiers::NONE));
        assert!(bindings.matches_exact(inline, Key::Num3, Modifiers::NONE));
        assert!(bindings.matches_exact(
            ShortcutAction::QuickFixMathOption(QuickFixSlot::One),
            Key::Num1,
            Modifiers::NONE
        ));
        assert!(bindings.conflicts().is_empty());
    }

    #[test]
    fn defaults_cover_every_action_and_have_no_platform_collisions() {
        for platform in [ShortcutPlatform::MacOs, ShortcutPlatform::Other] {
            let bindings = ShortcutBindings::defaults(platform);
            assert_eq!(bindings.iter().count(), ShortcutAction::ALL.len());
            assert!(bindings.conflicts().is_empty());
            assert!(ShortcutAction::ALL.into_iter().all(
                |action| bindings.binding(action).is_some()
                    || matches!(
                        action,
                        ShortcutAction::NewTable
                            | ShortcutAction::RevertTo
                            | ShortcutAction::LatexDiff
                            | ShortcutAction::TexDocumentation
                            | ShortcutAction::ImportCitation
                            | ShortcutAction::CommentUnusedTexLabels
                            | ShortcutAction::UnnumberUnusedTexEquations
                            | ShortcutAction::AddMissingTexLabels
                            | ShortcutAction::Overleaf
                            | ShortcutAction::UndoHistory
                            | ShortcutAction::CompareUndoVersions
                            | ShortcutAction::Help
                            | ShortcutAction::WindowTheme
                            | ShortcutAction::EditTable
                            | ShortcutAction::NewFromTemplate
                            | ShortcutAction::MakeDemoFile
                            | ShortcutAction::ComfyPreview
                            | ShortcutAction::RedoAlternate
                            | ShortcutAction::FormatTexCodeBlock
                            | ShortcutAction::ToggleVimMode
                    )
            ));
        }

        assert_eq!(
            ShortcutBindings::defaults(ShortcutPlatform::MacOs)
                .display(ShortcutAction::FindReplace)
                .as_deref(),
            Some("Cmd+Option+F")
        );
        assert_eq!(
            ShortcutBindings::defaults(ShortcutPlatform::Other)
                .display(ShortcutAction::FindReplace)
                .as_deref(),
            Some("Ctrl+H")
        );
    }

    #[test]
    fn command_palette_default_is_unambiguous_and_configurable_on_each_platform() {
        let action = ShortcutAction::CommandPalette;
        assert_eq!(action.id(), "application.command_palette");
        assert_eq!(action.label(), "Command palette");
        assert_eq!(action.group(), "Application");
        let expected = ShortcutChord::parse("Primary+Shift+P").unwrap();
        for platform in [ShortcutPlatform::MacOs, ShortcutPlatform::Other] {
            let defaults = ShortcutBindings::defaults(platform);
            assert_eq!(defaults.binding(action), Some(expected));
            assert_eq!(
                defaults.action_for_key_event(egui::Key::P, expected.egui().modifiers),
                Some(action)
            );
            assert!(defaults.conflicts().is_empty());
            for (candidate, chord) in defaults.iter() {
                if candidate != action {
                    assert_ne!(
                        chord.map(|chord| chord.collision_key(platform)),
                        Some(expected.collision_key(platform)),
                        "{candidate:?} conflicts with the command palette"
                    );
                }
            }
            let mut overrides = ShortcutOverrides::default();
            let custom = ShortcutChord::parse("Primary+Shift+K").unwrap();
            overrides.assign(action, custom, platform);
            let restored: ShortcutOverrides =
                serde_json::from_str(&serde_json::to_string(&overrides).unwrap()).unwrap();
            assert_eq!(
                ShortcutBindings::from_overrides(platform, &restored).binding(action),
                Some(custom)
            );
            overrides.set(action, None);
            assert_eq!(
                ShortcutBindings::from_overrides(platform, &overrides).binding(action),
                None
            );
            overrides.reset(action);
            assert_eq!(
                ShortcutBindings::from_overrides(platform, &overrides).binding(action),
                Some(expected)
            );
        }
    }

    #[test]
    fn parser_canonicalizes_aliases_and_rejects_ambiguous_input() {
        let chord = ShortcutChord::parse("cmd + option + shift + /").unwrap();
        assert_eq!(chord.config_string(), "Primary+Alt+Shift+Slash");
        assert_eq!(chord.display(ShortcutPlatform::MacOs), "Cmd+Option+Shift+/");
        assert_eq!(chord.display(ShortcutPlatform::Other), "Ctrl+Alt+Shift+/");
        assert_eq!(
            ShortcutChord::parse("Ctrl+Ctrl+F"),
            Err(ShortcutParseError::DuplicateModifier("Control"))
        );
        assert_eq!(
            ShortcutChord::parse("Primary+F+G"),
            Err(ShortcutParseError::MultipleKeys)
        );
        assert_eq!(
            ShortcutChord::parse("Primary"),
            Err(ShortcutParseError::MissingKey)
        );
        assert!(matches!(
            ShortcutChord::parse("Primary+BrowserBack"),
            Err(ShortcutParseError::UnsupportedKey(_))
        ));

        let captured = KeyboardShortcut::new(
            Modifiers {
                ctrl: true,
                command: true,
                shift: true,
                ..Modifiers::NONE
            },
            egui::Key::K,
        );
        assert_eq!(
            ShortcutChord::from_egui(captured, ShortcutPlatform::Other)
                .unwrap()
                .config_string(),
            "Primary+Shift+K"
        );
    }

    #[test]
    fn capture_requires_a_modifier_for_printable_keys() {
        assert_eq!(
            ShortcutChord::parse("A"),
            Err(ShortcutParseError::ModifierRequired)
        );
        assert_eq!(
            ShortcutChord::parse("Shift+A"),
            Err(ShortcutParseError::ModifierRequired)
        );
        assert_eq!(
            ShortcutChord::from_egui(
                KeyboardShortcut::new(Modifiers::NONE, egui::Key::A),
                ShortcutPlatform::MacOs,
            ),
            Err(ShortcutParseError::ModifierRequired)
        );
        assert_eq!(
            ShortcutChord::from_egui(
                KeyboardShortcut::new(Modifiers::SHIFT, egui::Key::A),
                ShortcutPlatform::MacOs,
            ),
            Err(ShortcutParseError::ModifierRequired)
        );
        assert!(
            ShortcutChord::from_egui(
                KeyboardShortcut::new(Modifiers::NONE, egui::Key::F8),
                ShortcutPlatform::MacOs,
            )
            .is_ok()
        );
    }

    #[test]
    fn malformed_override_value_does_not_discard_valid_neighbors() {
        let overrides: ShortcutOverrides = serde_json::from_value(serde_json::json!({
            "file.save": "Primary+Shift+K",
            "file.open": 42,
            "view.preview": null
        }))
        .unwrap();
        assert!(overrides.get(ShortcutAction::Open).is_none());
        assert_eq!(overrides.get(ShortcutAction::Preview), Some(None));
        assert_eq!(
            overrides
                .get(ShortcutAction::Save)
                .flatten()
                .unwrap()
                .config_string(),
            "Primary+Shift+K"
        );
    }

    #[test]
    fn persisted_overrides_normalize_without_poisoning_valid_entries() {
        let mut overrides: ShortcutOverrides = serde_json::from_str(
            r#"{
                "file.save": "cmd + shift + s",
                "edit.copy": null,
                "edit.find": "Primary+NoSuchKey",
                "future.action": "Primary+Q"
            }"#,
        )
        .unwrap();
        let report = overrides.normalize();
        assert_eq!(
            report,
            ShortcutNormalization {
                unknown_actions: 1,
                invalid_bindings: 1,
            }
        );
        assert_eq!(
            serde_json::to_value(&overrides).unwrap(),
            serde_json::json!({
                "edit.copy": null,
                "file.save": "Primary+Shift+S",
            })
        );
    }

    #[test]
    fn explicit_override_wins_over_a_conflicting_default() {
        let mut overrides = ShortcutOverrides::default();
        overrides.set(
            ShortcutAction::Save,
            Some(ShortcutChord::parse("Primary+O").unwrap()),
        );
        let bindings = ShortcutBindings::from_overrides(ShortcutPlatform::MacOs, &overrides);
        assert_eq!(
            bindings.display(ShortcutAction::Save).as_deref(),
            Some("Cmd+O")
        );
        assert_eq!(bindings.binding(ShortcutAction::Open), None);
        assert_eq!(
            bindings.conflicts(),
            [ShortcutConflict {
                winner: ShortcutAction::Save,
                unbound: ShortcutAction::Open,
                chord: ShortcutChord::parse("Primary+O").unwrap(),
            }]
        );
    }

    #[test]
    fn colliding_persisted_overrides_use_stable_action_order() {
        let mut overrides = ShortcutOverrides::default();
        let chord = ShortcutChord::parse("Primary+Q").unwrap();
        overrides.set(ShortcutAction::Preview, Some(chord));
        overrides.set(ShortcutAction::Save, Some(chord));
        let bindings = ShortcutBindings::from_overrides(ShortcutPlatform::Other, &overrides);
        assert_eq!(bindings.binding(ShortcutAction::Save), Some(chord));
        assert_eq!(bindings.binding(ShortcutAction::Preview), None);
        assert_eq!(bindings.conflicts()[0].winner, ShortcutAction::Save);
        assert_eq!(bindings.conflicts()[0].unbound, ShortcutAction::Preview);
    }

    #[test]
    fn assignment_clears_hidden_persisted_owners_so_the_new_action_wins() {
        let mut overrides = ShortcutOverrides::default();
        let chord = ShortcutChord::parse("Primary+Q").unwrap();
        overrides.set(ShortcutAction::Save, Some(chord));
        overrides.set(ShortcutAction::Preview, Some(chord));
        assert_eq!(
            ShortcutBindings::from_overrides(ShortcutPlatform::Other, &overrides)
                .binding(ShortcutAction::Save),
            Some(chord)
        );

        assert_eq!(
            overrides.assign(ShortcutAction::CaptureUi, chord, ShortcutPlatform::Other,),
            Some(ShortcutAction::Save)
        );
        let bindings = ShortcutBindings::from_overrides(ShortcutPlatform::Other, &overrides);
        assert_eq!(bindings.binding(ShortcutAction::CaptureUi), Some(chord));
        assert_eq!(bindings.binding(ShortcutAction::Save), None);
        assert_eq!(bindings.binding(ShortcutAction::Preview), None);
        assert_eq!(overrides.get(ShortcutAction::Save), Some(None));
        assert_eq!(overrides.get(ShortcutAction::Preview), Some(None));
    }

    #[test]
    fn assignment_displaces_the_old_owner_and_reset_is_explicit() {
        let mut overrides = ShortcutOverrides::default();
        let chord = ShortcutChord::parse("Primary+O").unwrap();
        assert_eq!(
            overrides.assign(ShortcutAction::Save, chord, ShortcutPlatform::MacOs),
            Some(ShortcutAction::Open)
        );
        let bindings = ShortcutBindings::from_overrides(ShortcutPlatform::MacOs, &overrides);
        assert_eq!(bindings.binding(ShortcutAction::Save), Some(chord));
        assert_eq!(bindings.binding(ShortcutAction::Open), None);
        assert_eq!(overrides.get(ShortcutAction::Save), Some(Some(chord)));
        assert_eq!(overrides.get(ShortcutAction::Open), Some(None));

        overrides.reset(ShortcutAction::Save);
        assert_eq!(overrides.get(ShortcutAction::Save), None);
        assert_eq!(
            ShortcutBindings::from_overrides(ShortcutPlatform::MacOs, &overrides)
                .binding(ShortcutAction::Save),
            Some(ShortcutChord::parse("Primary+S").unwrap())
        );
        assert_eq!(
            ShortcutBindings::from_overrides(ShortcutPlatform::MacOs, &overrides)
                .binding(ShortcutAction::Open),
            None
        );
        overrides.reset_all();
        assert!(overrides.is_empty());
        assert_eq!(
            ShortcutBindings::from_overrides(ShortcutPlatform::MacOs, &overrides)
                .binding(ShortcutAction::Open),
            Some(chord)
        );
    }

    #[test]
    fn concrete_key_resolution_uses_the_most_specific_effective_owner() {
        let defaults = ShortcutBindings::defaults(ShortcutPlatform::MacOs);
        assert_eq!(
            defaults.action_for_key_event(egui::Key::C, Modifiers::COMMAND | Modifiers::SHIFT),
            Some(ShortcutAction::Copy)
        );

        let mut overrides = ShortcutOverrides::default();
        overrides.assign(
            ShortcutAction::Save,
            ShortcutChord::parse("Primary+Shift+C").unwrap(),
            ShortcutPlatform::MacOs,
        );
        overrides.set(ShortcutAction::Copy, None);
        let rebound = ShortcutBindings::from_overrides(ShortcutPlatform::MacOs, &overrides);
        assert_eq!(
            rebound.action_for_key_event(egui::Key::C, Modifiers::COMMAND | Modifiers::SHIFT),
            Some(ShortcutAction::Save)
        );
        assert_eq!(
            rebound.action_for_key_event(egui::Key::C, Modifiers::COMMAND),
            None
        );
    }

    #[test]
    fn appkit_equivalents_cover_printable_navigation_and_function_keys() {
        for (text, expected) in [
            ("Primary+A", "a"),
            ("Primary+1", "1"),
            ("Primary+/", "/"),
            ("Primary+Up", "\u{F700}"),
            ("Primary+F12", "\u{F70F}"),
            ("Primary+Delete", "\u{F728}"),
        ] {
            assert_eq!(
                ShortcutChord::parse(text).unwrap().appkit_key_equivalent(),
                expected
            );
        }
    }
}

#[cfg(test)]
mod autofix_tests {
    use super::*;
    #[test]
    fn tex_autofix_chord_wins_over_format_and_find_without_collisions() {
        for platform in [ShortcutPlatform::MacOs, ShortcutPlatform::Other] {
            let bindings = ShortcutBindings::defaults(platform);
            let chord = bindings.binding(ShortcutAction::Autofix).unwrap();
            assert_eq!(chord, ShortcutChord::primary(egui::Key::F).alt().shift());
            assert!(bindings.conflicts().is_empty());
            let context = egui::Context::default();
            context
                .run_ui(
                    egui::RawInput {
                        events: vec![egui::Event::Key {
                            key: chord.key,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: chord.egui().modifiers,
                        }],
                        ..Default::default()
                    },
                    |ui| {
                        assert_eq!(
                            ui.input_mut(|input| crate::native_menu::consume_shortcut(
                                input,
                                &bindings,
                                |_| true
                            )),
                            Some(crate::native_menu::AppCommand::Autofix)
                        );
                    },
                )
                .drop_without_applying_deltas();
        }
    }
}
