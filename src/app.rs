mod activity_panel;
mod autofix;
mod bibliography;
mod build;
#[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
mod desktop_inspection;
mod diagnostic_fix;
mod disk_preview;
mod encoding_import;
mod folder_tracking;
mod formatting;
mod history_restore;
mod history_run;
mod icon_sheet;
pub(crate) mod icons;
mod liquid;
mod local_formatting;
mod ltex;
mod pdf_actions;
mod pdf_output;
mod pdf_print;
mod problems;
mod settings_writing;
mod templates;
mod tex;
mod tex_inline_hints;
mod tex_magic;
mod tex_quick_fix;
mod tex_refactor;
mod window_theme;
mod writing;
use icons::{UiIcon, icon_button, paint_ui_icon, square_icon_button, static_icon};
#[cfg(test)]
use icons::{closed_eye_icon_geometry, eye_icon_geometry, refresh_icon_geometry};
pub(crate) mod code_editor;
mod command_palette;
mod completion_popup;
mod diagnostic_corrections;
mod dictionary;
mod navigation;
mod palette_actions;
mod palette_workspace;
mod settings_controls;
mod tool_drafts;
mod tool_reference;
use navigation::EditorSelection;
mod explorer_view;
use explorer_view::git_command_opens_explorer;
#[cfg(test)]
use explorer_view::{
    EXPLORER_SECTION_MIN_BODY_HEIGHT, explorer_section, explorer_section_body_height,
    explorer_section_state_id, workspace_asset_hover_rect, workspace_entry_color,
    workspace_entry_label, workspace_entry_resolved_color,
};
#[cfg(test)]
use explorer_view::{
    ExplorerSectionLayout, ExplorerSectionsSpec, add_workspace_nodes,
    available_explorer_section_body_height, explorer_section_open_states, normalize_explorer_query,
    open_workspace_ancestors_for_path, reference_entry_matches_query, set_explorer_section_open,
    show_explorer_sections, show_project_index_section, workspace_node_matches_query,
    workspace_tree_state_id,
};
mod layout_picker;
use layout_picker::{layout_popup_size, show_layout_popup_ui};
mod popup_layout;
#[cfg(test)]
use popup_layout::app_popup_scroll_id;
use popup_layout::{
    clamp_popup_above_anchor, clamp_popup_anchor, command_popup_size, editor_context_menu_size,
    editor_menu_content_height, editor_menu_geometry, editor_menu_row_specs,
    editor_menu_separators, editor_parent_column, show_popup_contents, status_log_popup_size,
    workspace_context_menu_size,
};
mod package_browser;
use package_browser::{PackageBrowserAction, PackageFilter, show_package_browser_ui};
#[cfg(test)]
mod editor_effect_tests;
#[cfg(test)]
mod editor_frame_tests;
mod editor_layout;
#[cfg(test)]
mod editor_particle_action_tests;
mod editor_particles;
pub(crate) use editor_particles::Renderer as ParticleRenderer;
mod citation;
mod editor_read_only;
mod editor_scroll;
mod editor_surface;
mod editor_view;
#[cfg(test)]
mod git_toolbar_tooltip_tests;
mod latexdiff;
mod latexdiff_compile;
mod overleaf_presence;
mod table_editor;
mod table_samples;
mod table_workbench;
mod tex_actions;
mod tex_documentation;
mod version_history;
use crate::editor_data::TableTarget;
use table_editor::show_table_editor_ui;
use table_workbench::TableEditorDialog;
mod diagnostic_regions;
mod extra_shortcuts;
mod filter_bar;
mod find_bar;
mod format_regions;
mod git_actions;
mod git_diff;
mod git_setup;
mod history_diff;
mod image_view;
mod lifecycle;
mod math_format;
mod mitex_mode;
mod overleaf;
mod overleaf_input;
mod owned_child;
mod panel_handles;
mod parked_panes;
mod parked_surface;
pub(crate) use tooltips::native_hover_text;
pub(crate) mod save_conflict;
mod saves;
mod tabs;
mod terminal_panel;
use crate::terminal::{BottomPanel, MAX_TERMINAL_PANES, PanelTab, TerminalTabs, terminal_id};
mod demo;
#[cfg(test)]
mod empty_startup_tests;
mod workspace_actions;
mod workspace_creation;
mod workspace_switch;
#[cfg(test)]
mod workspace_switch_tests;
mod workspace_view;
use lifecycle::{BackgroundActivity, DocumentLifecycle};
mod help;
#[cfg(test)]
mod ime_geometry_tests;
mod native_views;
mod pdfium_render_settle;
mod pdfium_view;
mod preview_controls;
mod preview_follow;
mod preview_jump;
mod preview_palette;
#[cfg(test)]
mod punctuation_input_tests;
mod reading_mode;
mod reveal;
mod settings_navigation;
mod settings_panel;
mod settings_resources;
mod settings_snippets;
mod settings_view;
mod settings_window;
mod shortcut_editor;
#[cfg(test)]
mod snippet_completion_tests;
mod snippet_window;
#[cfg(test)]
mod snippet_window_integration_tests;
mod status_history;
mod status_overlay;
mod synctex;
mod tooltips;
pub(crate) mod vim;
mod vim_editor;
use find_bar::FindBarState;
use settings_window::SettingsWindow;
use shortcut_editor::ShortcutEditorState;
pub(crate) use tooltips::git_hunk_hover;
use tooltips::*;
mod qa;
use qa::{QaSession, source_editor_snapshot_scroll_offset};
#[cfg(test)]
use qa::{STICKY_CONTEXT_SNAPSHOT_SOURCE, SceneDocument, prepare_sticky_context_snapshot_document};

use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, mpsc},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tiptoptyp::save_transaction::{ExpectedDiskState, SaveInput, SaveIntent, fingerprint};
use tiptoptyp_core::geometry::{EguiRect, NativeRect, ViewportTransform};
#[cfg(test)]
use tiptoptyp_core::text::{LspPosition, LspRange};
use tiptoptyp_core::text::{LspTextEdit, ScalarOffset};
use tiptoptyp_core::text::{lsp_position_at_scalar, scalar_position_at};

use eframe::egui::{
    self, Align, Color32, ColorImage, KeyboardShortcut, Layout, Modifiers, Pos2, Rect, RichText,
    Sense, Stroke, StrokeKind, TextureOptions, Vec2,
    text::{CCursor, CCursorRange},
};
#[cfg(test)]
use egui_ltreeview::{TreeView, TreeViewState};
use rfd::AsyncFileDialog;

#[cfg(test)]
use crate::explorer::ExplorerSection;
#[cfg(test)]
use crate::project_index::analyze_project;
use crate::{
    asset::{AssetLoader, AssetThumbnailLoader, LoadedAsset},
    capabilities::CapabilityCache,
    child_view::{
        ChildViewHost, ChildViewSpec, ModalFocus, POPUP_BLUR_GRACE, PopupFocus,
        scoped_child_viewport_id, viewport_scoped_id,
    },
    compiler::{ArtifactKey, Compiler},
    diagnostics::{
        Diagnostic, DiagnosticLocation, DiagnosticReport, DiagnosticSeverity, DiagnosticSource,
        normalize_diagnostics,
    },
    document::{DocumentKey, DocumentKind, DocumentSession, EditorSnapshot},
    editor_data::{EditorDerivedData, FontArgumentTarget, LineDiagnostic},
    editor_features::{
        EditableTable, PreviewAssetKind, SourceEdit, StickyContextQuery, StickyContextRow,
        editable_table_at,
    },
    explorer::{ExplorerOrder, ExplorerPanelState},
    font_catalog::{FontCatalog, FontFamily, ignored_workspace_directory, is_font_path},
    generic_highlight::GenericSyntaxHighlighter,
    highlight::SyntaxHighlighter,
    index_jobs::{Poll as ProjectIndexPoll, ProjectIndexClient, ProjectIndexInput},
    language_support::{LanguageServiceKind, LanguageSupport},
    native_menu::{
        AppCommand, CommandMenu, CommandRequirement, NativeMenuCommandQueue, command_spec,
        command_specs, consume_shortcut, consume_shortcut_count,
    },
    package_catalog::{PackageCatalogLoad, PackageRoots},
    pdf::PreviewPage,
    presentation::{
        ActiveThemeRequest, AppliedPresentation, ResolvedPresentationRequest,
        active_theme_preference, load_active_theme_or_fallback, scoped_theme_choice,
        scoped_theme_request, theme_request_for_appearance,
    },
    preview::{
        PAGE_GAP, PAGE_MARGIN, PDF_POINTS_PER_PREVIEW_PIXEL, PreviewController, PreviewEffect,
        PreviewStatus, PreviewStatusSnapshot, PreviewTexture, PreviewTransition,
        PreviewTransitionEvent, ResidentPreviewTexture, ServiceState, dark_preview_rgba,
        page_stack_geometry, stack_height, visible_page,
    },
    project_index::ProjectIndex,
    screenshot::{CaptureController, CaptureThemeProfile, UiCaptureStep, UiSnapshotScene},
    settings::{
        AppSettings, ColorThemeChoice, DEFAULT_UI_FONT_WEIGHT, DEFAULT_UI_SCALE_PERCENT,
        PreviewPreference, SourcePreviewTrigger, normalize_workspace_root,
    },
    shortcuts::{
        ShortcutAction, ShortcutBindings, ShortcutChord, ShortcutPlatform, consume_shortcut_action,
    },
    sublime_theme::{self, ImportedTheme, Rgba},
    syntax_theme::{ResolvedTypstStyles, TypstSyntaxRole},
    theme::{self, METRICS},
    tinymist::{
        CompletionItem, DiagnosticSeverity as LspDiagnosticSeverity, Generation, InvertColors,
        LspDiagnostic, PreviewRefresh, TextDocument, TinymistConfig, TinymistEvent,
        TinymistSidecar, UnsavedTextDocument,
    },
    toolchain::{ToolKind, ToolResolution, resolve_tool},
    worker::{LatestJob, LatestJobPoll},
    workflow::{
        AppModal, AppModalChoice, DeferredDocumentAction, DialogPoll, DocumentDialogRequest,
        DocumentDialogTarget, DocumentWorkflow, ExportDialogRequest, NoticeKind, PdfSource,
        PdfWriteIntent, PendingDialog, PendingDocumentAction, PendingExport, poll_dialog,
    },
    workspace::{WorkspaceNode, WorkspaceSnapshot, WorkspaceTree},
    workspace_service::{WorkspaceClient, WorkspaceEvent},
};

#[cfg(test)]
use crate::editor_features::{StickyContextKind, sticky_context_rows};
#[cfg(test)]
use crate::presentation::{ThemeSourceRequest, load_active_theme};

const COMPILE_DEBOUNCE: Duration = Duration::from_millis(60);
const AUTOSAVE_RETRY_DELAY: Duration = Duration::from_secs(2);
const PROJECT_INDEX_DEBOUNCE: Duration = Duration::from_millis(180);
const MIN_PREVIEW_ZOOM: f32 = 0.2;
const MAX_PREVIEW_ZOOM: f32 = 6.0;
const STATUS_LOG_LIMIT: usize = 100;
const ACTION_STATUS_DURATION: Duration = Duration::from_secs(4);
const ERROR_STATUS_DURATION: Duration = Duration::from_secs(8);
const STATUS_LOG_TIMESTAMP_WIDTH: f32 = 74.0;
const STATUS_LOG_ROW_HEIGHT: f32 = 24.0;
const STICKY_CONTEXT_MAX_VIEWPORT_FRACTION: f32 = 0.45;
const STICKY_CONTEXT_STACK_RESOLUTION_LIMIT: usize = 32;
const STICKY_CONTEXT_BOTTOM_COVER: f32 = 1.0;
const STICKY_CONTEXT_SNAPSHOT_SCROLL_OFFSET: f32 = 176.0;

fn explorer_panel_id(context: &egui::Context) -> egui::Id {
    viewport_scoped_id(context, "filesystem")
}

/// The editor panel shares one egui context across document windows, so its
/// id must be viewport-scoped like the explorer's. A global id lets one
/// window's independent-divider adjustment move another window's preview
/// divider through the shared panel state.
fn editor_panel_id(context: &egui::Context) -> egui::Id {
    viewport_scoped_id(context, "editor")
}

fn explorer_width_restored_rect(rect: Rect, width: f32) -> Rect {
    Rect::from_min_size(rect.min, Vec2::new(width, rect.height()))
}

const ASSET_HOVER_CARD_MAX_IMAGE: Vec2 = Vec2::new(420.0, 300.0);
const ASSET_HOVER_LOADING_SIZE: Vec2 = Vec2::new(260.0, 112.0);
const ASSET_HOVER_ERROR_SIZE: Vec2 = Vec2::new(360.0, 144.0);
const WIDGET_PASTE_ADMISSION_FRAME_BUDGET: u64 = 8;

fn tinymist_restart_required(
    preview_preference_changed: bool,
    tinymist_service_changed: bool,
    refresh_tools: bool,
) -> bool {
    preview_preference_changed || tinymist_service_changed || refresh_tools
}

const fn close_request_requires_confirmation(
    close_requested: bool,
    dirty: bool,
    allow_close: bool,
    snapshot_scene: bool,
) -> bool {
    close_requested && dirty && !allow_close && !snapshot_scene
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Code,
    Split,
    Preview,
}

impl ViewMode {
    fn shows_code(self) -> bool {
        matches!(self, Self::Code | Self::Split)
    }

    fn shows_preview(self) -> bool {
        matches!(self, Self::Split | Self::Preview)
    }
}

fn source_preview_available_for(document_kind: DocumentKind, designated: bool) -> bool {
    LanguageSupport::for_document(document_kind).build.is_some() || designated
}

/// Returns a scalar offset and the next folded-byte search position.
fn find_next_preview_source(source: &str, query: &str, start: usize) -> Option<(usize, usize)> {
    if query.is_empty() {
        return None;
    }
    let mut folded = String::new();
    let mut scalar_at_byte = Vec::new();
    for (scalar, value) in source.chars().enumerate() {
        for lower in value.to_lowercase() {
            let old_len = folded.len();
            folded.push(lower);
            scalar_at_byte.extend(std::iter::repeat_n(scalar, folded.len() - old_len));
        }
    }
    let query = query.to_lowercase();
    let mut start = start.min(folded.len());
    while !folded.is_char_boundary(start) {
        start -= 1;
    }
    let found = folded[start..]
        .find(&query)
        .map(|offset| start + offset)
        .or_else(|| folded[..start].find(&query))?;
    Some((scalar_at_byte[found], found + query.len()))
}

fn preview_visible_for(document_kind: DocumentKind, view_mode: ViewMode, designated: bool) -> bool {
    document_kind.preview_only()
        || (source_preview_available_for(document_kind, designated) && view_mode.shows_preview())
}

const fn compilation_run_allowed(
    paused: bool,
    export_pending: bool,
    screenshot_pending: bool,
) -> bool {
    !paused || export_pending || screenshot_pending
}

const fn tinymist_preview_refresh(paused: bool) -> PreviewRefresh {
    if paused {
        // tiptoptyp never emits textDocument/didSave. Tinymist therefore keeps
        // serving the currently rendered document while its LSP still receives
        // every didChange needed by diagnostics, hover, formatting, and
        // completion.
        PreviewRefresh::OnSave
    } else {
        PreviewRefresh::OnType
    }
}

fn tinymist_language_features_ready(
    document_kind: DocumentKind,
    lsp_ready: bool,
    current_document_open: bool,
) -> bool {
    LanguageSupport::for_document(document_kind).language_service
        == Some(LanguageServiceKind::Tinymist)
        && lsp_ready
        && current_document_open
}

fn pdf_output_requires_new_artifact(
    from_compiler: bool,
    automatic_preview_paused: bool,
    compile_scheduled: bool,
    status: PreviewStatus,
) -> bool {
    !matches!(status, PreviewStatus::Ready(_))
        || (from_compiler && (automatic_preview_paused || compile_scheduled))
}

fn pdf_artifact_reusable_for_output(
    artifact_key: Option<ArtifactKey>,
    has_pdf: bool,
    document_revision: u64,
    requires_new_artifact: bool,
) -> bool {
    !requires_new_artifact
        && has_pdf
        && artifact_key.is_some_and(|key| key.revision == document_revision)
}

fn default_compile_pdf_path(
    designated_preview: Option<&Path>,
    document_kind: DocumentKind,
    document_path: Option<&Path>,
) -> Option<PathBuf> {
    let source = designated_preview.or_else(|| {
        if document_kind.typesetting_language().is_some() {
            document_path
        } else {
            None
        }
    })?;
    let mut output = source.to_path_buf();
    output.set_extension("pdf");
    Some(output)
}

const fn compilation_toggle_copy(paused: bool) -> (&'static str, &'static str) {
    if paused {
        ("Resume", "Resume preview updates")
    } else {
        ("Pause", "Pause preview updates")
    }
}

/// Pause stops the compiler worker feed that drives the preview, so it exists
/// only for CLI builds. Tinymist's interactive preview
/// has no pause path and keeps its own refresh button.
const fn compilation_pause_button_visible(
    build: Option<crate::language_support::BuildEngineKind>,
    interactive_requested: bool,
) -> bool {
    build.is_some() && !interactive_requested
}

fn compile_button_label(
    build: Option<crate::language_support::BuildEngineKind>,
    interactive_requested: bool,
    tex_engine: crate::tex::settings::BuildEngine,
) -> &'static str {
    match build {
        Some(crate::language_support::BuildEngineKind::Typst) => {
            if interactive_requested {
                "Tinymist"
            } else {
                "Typst"
            }
        }
        Some(crate::language_support::BuildEngineKind::Tex) => tex_engine.label(),
        Some(crate::language_support::BuildEngineKind::Markdown) => "Markdown",
        None => "Compile",
    }
}

const fn compile_button_enabled(
    source_preview_available: bool,
    interactive_requested: bool,
    preview_kind: DocumentKind,
    tex_build_enabled: bool,
) -> bool {
    source_preview_available
        && (interactive_requested
            || !matches!(preview_kind, DocumentKind::Tex)
            || tex_build_enabled)
}

const fn compilation_notice(paused: bool) -> (&'static str, NoticeKind) {
    if paused {
        ("Automatic preview updates paused", NoticeKind::Info)
    } else {
        ("Automatic preview updates resumed", NoticeKind::Success)
    }
}

const fn snapshot_scene_hides_preview_pages(scene: Option<UiSnapshotScene>) -> bool {
    matches!(scene, Some(UiSnapshotScene::PreviewCompiling))
}

const fn settled_snapshot_preview_status(
    scene: UiSnapshotScene,
    has_pages: bool,
) -> Option<PreviewStatus> {
    if !has_pages {
        // Do not replace Waiting/Compiling while the deterministic fixture is
        // still producing the raster that gates its main-viewport capture.
        return None;
    }
    match scene {
        UiSnapshotScene::Main
        | UiSnapshotScene::Tabs
        | UiSnapshotScene::TabsPdf
        | UiSnapshotScene::TabsImage
        | UiSnapshotScene::FindReplace
        | UiSnapshotScene::TerminalPanel => Some(PreviewStatus::Ready(Duration::ZERO)),
        UiSnapshotScene::ProblemsPanel => Some(PreviewStatus::Error),
        _ => None,
    }
}

const fn retain_preview_surface_for_restart(
    handoff_requested: bool,
    preview_will_restart: bool,
    has_preview_url: bool,
    has_webview: bool,
) -> bool {
    handoff_requested && preview_will_restart && has_preview_url && has_webview
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn webview_navigation_required(
    current_url: Option<&str>,
    next_url: &str,
    reload_pending: bool,
) -> bool {
    reload_pending || current_url != Some(next_url)
}

fn source_preview_jump_gesture(
    trigger: SourcePreviewTrigger,
    clicked: bool,
    double_clicked: bool,
    command: bool,
    web_link_clicked: bool,
) -> bool {
    if web_link_clicked {
        return false;
    }
    match trigger {
        SourcePreviewTrigger::Click => clicked,
        SourcePreviewTrigger::DoubleClick => double_clicked,
        SourcePreviewTrigger::ModifierClick => clicked && command,
        SourcePreviewTrigger::Disabled => false,
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct PreviewNavigationContext {
    base_url: String,
    project_root: PathBuf,
    source_dir: Option<PathBuf>,
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[derive(Debug, Clone, PartialEq, Eq)]
enum PreviewNavigationAction {
    Embed,
    Dispatch(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Notice {
    message: String,
    kind: NoticeKind,
}

#[derive(Debug, Clone)]
struct StatusLogEntry {
    timestamp: String,
    input: Option<String>,
    detail: String,
    kind: NoticeKind,
    overlay_since: Option<Instant>,
}

struct RecentAction {
    notice: Notice,
    expires: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExternalFileObservation {
    Present(u64),
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ExternalFileStamp {
    len: u64,
    modified: Option<SystemTime>,
}

fn external_file_stamp(path: &Path) -> std::io::Result<ExternalFileStamp> {
    let metadata = fs::metadata(path)?;
    Ok(ExternalFileStamp {
        len: metadata.len(),
        modified: metadata.modified().ok(),
    })
}

#[derive(Debug, Clone, Copy)]
struct EditorAttention {
    char_index: usize,
    armed_at: Instant,
    started: Option<Instant>,
    fixed_elapsed: Option<Duration>,
    animation: Option<crate::settings::RevealAnimation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreviewZoomAction {
    In,
    Out,
    Reset,
}

#[derive(Debug, Clone)]
struct EditorHoverState {
    key: DocumentKey,
    range: Range<usize>,
    request_token: u64,
    uri: String,
    version: i32,
    phase: HoverPhase,
}

#[derive(Debug, Clone)]
enum HoverPhase {
    Unrequested,
    Pending,
    Complete(Option<Arc<str>>),
    Unavailable,
}

impl EditorHoverState {
    fn accepts_response(&self, uri: &str, version: i32, request_token: u64) -> bool {
        matches!(self.phase, HoverPhase::Pending)
            && self.request_token == request_token
            && self.version == version
            && self.uri == uri
    }

    fn complete_response(
        &mut self,
        uri: &str,
        version: i32,
        request_token: u64,
        detail: Option<Arc<str>>,
    ) {
        if self.accepts_response(uri, version, request_token) {
            self.phase = HoverPhase::Complete(detail);
        }
    }

    fn detail(&self) -> Option<&Arc<str>> {
        match &self.phase {
            HoverPhase::Complete(detail) => detail.as_ref(),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum TooltipRequest {
    Pointer(Pos2),
    Caret { key: DocumentKey, cursor: usize },
}

#[derive(Debug, Clone, Copy)]
struct EditorCaretState {
    key: DocumentKey,
    char_index: usize,
    rect: Rect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CompletionProvenance {
    Local,
    Server {
        generation: Generation,
        uri: String,
        request_token: u64,
    },
}

impl CompletionProvenance {
    fn is_local(&self) -> bool {
        matches!(self, Self::Local)
    }

    fn is_current(&self, active_generation: Option<Generation>, active_uri: Option<&str>) -> bool {
        match self {
            Self::Local => true,
            Self::Server {
                generation, uri, ..
            } => active_generation == Some(*generation) && active_uri == Some(uri.as_str()),
        }
    }
}

#[derive(Debug, Clone)]
struct EditorCompletionState {
    key: DocumentKey,
    provenance: CompletionProvenance,
    version: i32,
    cursor: usize,
    // Cursor in `source`: canonical for LSP, displayed for local completions.
    source_cursor: usize,
    anchor: Rect,
    explicit: bool,
    is_incomplete: bool,
    selected: usize,
    items: Vec<CompletionItem>,
    all_items: Vec<CompletionItem>,
    source: String,
}

#[derive(Debug, Clone)]
struct EditorCompletionResponse {
    generation: Generation,
    uri: String,
    version: i32,
    request_token: u64,
    is_incomplete: bool,
    items: Vec<CompletionItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClipboardSemanticKind {
    Cut,
    Copy,
    Paste,
}

impl ClipboardSemanticKind {
    const fn key(self) -> egui::Key {
        match self {
            Self::Cut => egui::Key::X,
            Self::Copy => egui::Key::C,
            Self::Paste => egui::Key::V,
        }
    }

    const fn action(self) -> ShortcutAction {
        match self {
            Self::Cut => ShortcutAction::Cut,
            Self::Copy => ShortcutAction::Copy,
            Self::Paste => ShortcutAction::Paste,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PendingWidgetPaste {
    viewport: egui::ViewportId,
    expires_after_frame: u64,
}

impl PendingWidgetPaste {
    fn new(viewport: egui::ViewportId, requested_on_frame: u64) -> Self {
        Self {
            viewport,
            expires_after_frame: requested_on_frame
                .saturating_add(WIDGET_PASTE_ADMISSION_FRAME_BUDGET),
        }
    }

    fn admits(self, viewport: egui::ViewportId, frame: u64) -> bool {
        self.viewport == viewport && frame <= self.expires_after_frame
    }

    fn expired(self, frame: u64) -> bool {
        frame > self.expires_after_frame
    }
}

#[derive(Debug, Clone)]
struct DiagnosticTooltipOverlay {
    source: (DocumentKey, u64, u64),
    line: usize,
    origin: Rect,
    anchor: Pos2,
    severity: DiagnosticSeverity,
    detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolPickerTarget {
    Typst,
    Tinymist,
    Tex(ToolKind),
    SublimeTheme { dark_mode: bool },
    UiFont,
    CodeFont,
}

#[derive(Debug, Clone)]
struct RenameDialog {
    path: PathBuf,
    name: String,
    focus: bool,
    create: bool,
    error: Option<String>,
    edit_events: Vec<egui::Event>,
}

#[derive(Debug, Clone)]
enum WorkspaceMenuAction {
    Overleaf(overleaf::files::Action),
    Open(PathBuf),
    OpenInNewWindow(PathBuf),
    TogglePreview(PathBuf),
    Rename(PathBuf),
    NewFile {
        directory: PathBuf,
        tex: bool,
    },
    Duplicate(PathBuf),
    Delete(PathBuf),
    Copy {
        path: PathBuf,
        kind: WorkspaceCopyKind,
    },
    Reveal(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RecentWorkspaceAction {
    Open(PathBuf),
    Remove(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkspaceCopyKind {
    FileName,
    FilePath,
    RelativePath,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum EditorMenuAction {
    Command(AppCommand),
    RevealInPreview(preview_jump::SourceLocation),
    OpenLink(String),
    EditTable(BoundTableTarget),
    ConvertMath(crate::math_conversion::Target, String),
    Liquid(liquid::BoundSelection),
    SuggestFix(Box<diagnostic_fix::BoundDiagnostic>),
    Refactor(tex_refactor::Target, tex_refactor::Operation),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct BoundTableTarget {
    key: DocumentKey,
    target: Box<TableTarget>,
}

#[derive(Debug, Clone)]
struct TypstTableEditorDialog {
    table: EditableTable,
    original_call: String,
    insertion_prefix: Option<&'static str>,
    document_key: DocumentKey,
    focus_first_cell: bool,
    ui: table_editor::TableEditorState,
    error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TableEditorUiAction {
    Apply,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PreparedTableSourceEdit {
    byte_range: Range<usize>,
    replacement: String,
    cursor: usize,
}

/// A document-window request emitted by one editor session and fulfilled by
/// the process-wide application shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EditorWindowRequest {
    /// Create a clean untitled document in this workspace.
    New { workspace_root: PathBuf },
    /// Open a file or workspace in an independent session.
    Open(PathBuf),
}

struct FileImportResult {
    workspace: PathBuf,
    message: String,
    imported: Vec<PathBuf>,
    warning: Option<String>,
    follow_up: Option<workspace_actions::FileFollowUp>,
}

impl crate::worker::OperationSummary for FileImportResult {
    fn completion_summary(&self) -> String {
        self.warning.as_ref().map_or_else(
            || self.message.clone(),
            |warning| format!("{}\n{warning}", self.message),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditorWindowHost {
    Root,
    Secondary,
}

impl EditorWindowHost {
    fn is_root(self) -> bool {
        self == Self::Root
    }
}

enum AppPopup {
    CommandPalette {
        anchor: Pos2,
        editor: Option<Box<palette_actions::EditorContext>>,
        workspace: Box<palette_workspace::Origin>,
    },
    TexQuickFix {
        anchor: Pos2,
        panel: tex_quick_fix::Panel,
        model: Box<tex_quick_fix::Model>,
    },
    #[cfg(any(target_os = "macos", target_os = "windows", test))]
    PreviewSource {
        anchor: Pos2,
        window: egui::ViewportId,
        target: preview_jump::WebSourceLocation,
    },
    File {
        anchor: Pos2,
    },
    Edit {
        anchor: Pos2,
    },
    View {
        anchor: Pos2,
    },
    Layout {
        anchor: Pos2,
    },
    Workspace {
        anchor: Pos2,
        path: PathBuf,
        is_file: bool,
    },
    Editor {
        anchor: Pos2,
        source: Option<preview_jump::SourceLocation>,
        link: Option<String>,
        table: Option<BoundTableTarget>,
        math: Option<Box<crate::math_conversion::Target>>,
        liquid_selection: Option<liquid::BoundSelection>,
        refactor: Option<Box<tex_refactor::MenuTarget>>,
    },
    FontSelector {
        anchor: Pos2,
        target: FontArgumentTarget,
    },
    GitChunk {
        anchor: Pos2,
        chunk: crate::git::editor::ChunkDiff,
    },
    StatusLog {
        anchor: Pos2,
        history: Arc<Mutex<status_history::History>>,
    },
}

impl AppPopup {
    fn preview_source_window(&self) -> Option<egui::ViewportId> {
        #[cfg(any(target_os = "macos", target_os = "windows", test))]
        if let Self::PreviewSource { window, .. } = self {
            return Some(*window);
        }
        None
    }
}

#[derive(Debug, Clone)]
enum AppPopupAction {
    #[cfg(any(target_os = "macos", target_os = "windows", test))]
    RevealPreviewSource(preview_jump::WebSourceLocation),
    Palette {
        action: ShortcutAction,
        origin: palette_actions::Origin,
    },
    PaletteView {
        view: command_palette::ViewCommand,
        origin: palette_actions::Origin,
    },
    PaletteEditor {
        tab: u64,
        document: DocumentKey,
        action: EditorMenuAction,
    },
    PaletteQuit,
    PaletteWorkspace {
        origin: palette_workspace::Origin,
        command: palette_workspace::Command,
    },
    PaletteAutofix {
        tab: u64,
        document: DocumentKey,
        rule: crate::tex::autofix::Rule,
    },
    TexQuickFix {
        panel: tex_quick_fix::Panel,
        action: tex_quick_fix::Action,
    },
    Command(AppCommand),
    Editor(EditorMenuAction),
    Workspace(WorkspaceMenuAction),
    SetDocumentFont {
        target: FontArgumentTarget,
        family: String,
    },
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
enum SettingsSection {
    #[default]
    Appearance,
    Editor,
    CommentControls,
    Grammar,
    Autofixing,
    Writing,
    Preview,
    TypstTools,
    TexTools,
    Resources,
    Shortcuts,
    Snippets,
    Templates,
}

impl SettingsSection {
    const ALL: [Self; 13] = [
        Self::Appearance,
        Self::Editor,
        Self::CommentControls,
        Self::Grammar,
        Self::Autofixing,
        Self::Writing,
        Self::Preview,
        Self::TypstTools,
        Self::TexTools,
        Self::Resources,
        Self::Shortcuts,
        Self::Snippets,
        Self::Templates,
    ];

    const fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Editor => "Editor",
            Self::CommentControls => "Comment controls",
            Self::Grammar => "Grammar & spelling",
            Self::Autofixing => "Autofixing",
            Self::Writing => "Writing",
            Self::Preview => "Preview",
            Self::TypstTools => "Typst tools",
            Self::TexTools => "TeX tools",
            Self::Resources => "Resources",
            Self::Shortcuts => "Shortcuts",
            Self::Snippets => "Snippets",
            Self::Templates => "Templates",
        }
    }
}

macro_rules! settings_targets {
    ($($target:ident => $id:literal),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) enum SettingsTarget {
            $($target),+
        }

        impl SettingsTarget {
            const ALL: [Self; [$(stringify!($target)),+].len()] = [$(Self::$target),+];

            const fn id(self) -> &'static str {
                match self {
                    $(Self::$target => $id),+
                }
            }
        }
    };
}

settings_targets! {
    Appearance => "appearance",
    TypstSyntax => "typst_syntax",
    LightTheme => "light_theme",
    DarkTheme => "dark_theme",
    InvertColors => "invert_colors",
    HueShift => "hue_shift",
    ThemeColors => "theme_colors",
    PageTheme => "page_theme",
    DarkImages => "dark_images",
    SourceRevealAnimation => "source_reveal_animation",
    PreviewRevealAnimation => "preview_reveal_animation",
    EditorEffects => "editor_effects",
    WrapLines => "wrap_lines",
    VimMode => "vim_mode",
    VimKeyBindings => "vim_key_bindings",
    IndependentDividers => "independent_dividers",
    IndentationGuides => "indentation_guides",
    LocalUseHighlights => "local_use_highlights",
    TextHighlights => "text_highlights",
    LineNumbers => "line_numbers",
    StickyContextRows => "sticky_context_rows",
    AutoPairDelimiters => "auto_pair_delimiters",
    Indentation => "indentation",
    CommentControls => "comment_controls",
    AsciiPunctuation => "ascii_punctuation",
    EnglishGrammar => "english_grammar",
    HarperDictionary => "harper_dictionary",
    HarperRules => "harper_rules",
    HarperCapitalizedNames => "harper_capitalized_names",
    TexProseRules => "tex_prose_rules",
    Ltex => "ltex",
    LiquidGrammar => "liquid_grammar",
    LiquidFix => "liquid_fix",
    Autofix => "autofix",
    QuickFixKeys => "quick_fix_keys",
    Downloads => "downloads",
    Handwriting => "handwriting",
    UnicodeWarnings => "unicode_warnings",
    MitexDollars => "mitex_dollars",
    AutoFormatMath => "auto_format_math",
    Snippets => "snippets",
    Templates => "templates",
    GitDiffStyle => "git_diff_style",
    RainbowBrackets => "rainbow_brackets",
    AutoSave => "auto_save",
    AutoSaveDelay => "auto_save_delay",
    ParkInactiveWindows => "park_inactive_windows",
    ParkInactiveAfter => "park_inactive_after_ms",
    KeyboardShortcuts => "keyboard_shortcuts",
    ExplorerOrder => "explorer_order",
    InterfaceScale => "interface_scale",
    TitleBarMenus => "title_bar_menus",
    ToolbarStyle => "toolbar_style",
    CompactLayoutControls => "compact_layout_controls",
    FloatingStatusHistory => "floating_status_history",
    StatusInput => "status_input",
    FixedTabWidth => "fixed_tab_width",
    UiFont => "ui_font",
    UiFontWeight => "ui_font_weight",
    CodeFont => "code_font",
    CodeFontWeight => "code_font_weight",
    PreviewJump => "preview_jump",
    HoverDelay => "hover_delay",
    TypstCompiler => "typst_compiler",
    MarkdownPreamble => "markdown_preamble",
    TinymistLanguageServer => "tinymist_language_server",
    TinymistConfiguration => "tinymist_configuration",
    TexServices => "tex_services",
    TexNumberHints => "tex_number_hints",
    TexCitationSummaries => "tex_citation_summaries",
    TexLabelCounts => "tex_label_counts",
    TexResolvedPaths => "tex_resolved_paths",
    TexLabelPrefixes => "tex_label_prefixes",
    TexBuildEngine => "tex_build_engine",
    TexFormatter => "tex_formatter",
    TexDiagnostics => "tex_diagnostics",
    EmbeddedTexTools => "embedded_tex_tools",
    BibtexEditor => "bibtex_editor",
    BiberOptions => "biber_options",
    BiberCache => "biber_cache",
    LatexdiffSettings => "latexdiff_settings",
    TexlabConfiguration => "texlab_configuration",
    BadnessConfiguration => "badness_configuration",
    RefreshBinaryStatus => "refresh_binary_status",
    BrowseTypstPackages => "browse_typst_packages",
    PreviewBackend => "preview_backend",
    PreviewZoomSnapshot => "preview_zoom_snapshot",
    PreviewFollowEdits => "preview_follow_edits",
    TexPreviewFollowEdits => "tex_preview_follow_edits",
    ToolchainStatus => "toolchain_status",
    ProjectRoot => "project_root",
    UiScreenshots => "ui_screenshots",
}

impl SettingsTarget {
    const fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::TypstSyntax => "Typst syntax",
            Self::LightTheme => "Light theme",
            Self::DarkTheme => "Dark theme",
            Self::InvertColors => "Invert colors",
            Self::HueShift => "Hue shift",
            Self::ThemeColors => "Color adjustments",
            Self::PageTheme => "Page",
            Self::DarkImages => "Apply dark page appearance to images",
            Self::SourceRevealAnimation => "Reveal in source",
            Self::PreviewRevealAnimation => "Reveal in preview",
            Self::EditorEffects => "Editor effects",
            Self::WrapLines => "Wrap lines",
            Self::VimMode => "Vim mode",
            Self::VimKeyBindings => "Vim key bindings",
            Self::IndependentDividers => "Independent main dividers",
            Self::IndentationGuides => "Indentation guides",
            Self::LocalUseHighlights => "Highlight uses of local definitions",
            Self::TextHighlights => "Custom text highlights",
            Self::LineNumbers => "Line numbers",
            Self::StickyContextRows => "Sticky context rows",
            Self::AutoPairDelimiters => "Auto-close delimiters",
            Self::Indentation => "Tab inserts",
            Self::CommentControls => "Comment controls",
            Self::AsciiPunctuation => "Convert CJK punctuation to ASCII when typing",
            Self::Handwriting => "Handwriting recognition",
            Self::EnglishGrammar => "Harper spelling and grammar",
            Self::HarperDictionary => "Personal dictionary",
            Self::HarperRules => "Harper rule overrides",
            Self::HarperCapitalizedNames => "Harper: ignore capitalized names",
            Self::TexProseRules => "TeX prose rules",
            Self::Ltex => "LTeX+ spelling and grammar",
            Self::LiquidGrammar => "Liquid selection grammar",
            Self::LiquidFix => "Liquid fix suggestions",
            Self::Autofix => "TeX autofixing",
            Self::QuickFixKeys => "Quick Fix keys",
            Self::Downloads => "Downloaded resources",
            Self::UnicodeWarnings => "Flag invisible and confusable characters",
            Self::Snippets => "Snippets",
            Self::Templates => "Document templates",
            Self::MitexDollars => "Auto-enable miTeX in compatible Typst documents",
            Self::AutoFormatMath => "Format after math conversion",
            Self::GitDiffStyle => "Git diff style",
            Self::RainbowBrackets => "Rainbow brackets",
            Self::AutoSave => "Auto-save",
            Self::AutoSaveDelay => "Auto-save delay",
            Self::ParkInactiveWindows => "Reduce memory in inactive windows",
            Self::ParkInactiveAfter => "Reduce memory after",
            Self::KeyboardShortcuts => "Keyboard shortcuts…",
            Self::ExplorerOrder => "Explorer panel order",
            Self::InterfaceScale => "Interface scale",
            Self::TitleBarMenus => "Show title-bar menus",
            Self::ToolbarStyle => "Toolbar buttons",
            Self::CompactLayoutControls => "Compact layout controls",
            Self::FloatingStatusHistory => "Floating status history",
            Self::StatusInput => "Show shortcuts and clicks in status history",
            Self::FixedTabWidth => "Fixed tab width",
            Self::UiFont => "UI font",
            Self::UiFontWeight => "UI font weight",
            Self::CodeFont => "Code font",
            Self::CodeFontWeight => "Code font weight",
            Self::PreviewJump => "Source → preview gesture",
            Self::HoverDelay => "Hover delay",
            Self::TypstCompiler => "Typst compiler",
            Self::MarkdownPreamble => "Markdown preamble",
            Self::TexServices => "TeX tools",
            Self::TexNumberHints => "TeX reference and label numbers",
            Self::TexCitationSummaries => "TeX citation summaries",
            Self::TexLabelCounts => "TeX label usage counts",
            Self::TexResolvedPaths => "TeX resolved file paths",
            Self::TexLabelPrefixes => "TeX label prefixes",
            Self::TexBuildEngine => "TeX build engine",
            Self::TexFormatter => "TeX formatter",
            Self::TexDiagnostics => "TeX diagnostics",
            Self::EmbeddedTexTools => "TeX tools in auto-miTeX",
            Self::BibtexEditor => "BibTeX editor",
            Self::BiberOptions => "Biber options",
            Self::BiberCache => "Clear Biber cache",
            Self::LatexdiffSettings => "LaTeXdiff settings",
            Self::TexlabConfiguration => "TexLab configuration (JSON)",
            Self::BadnessConfiguration => "Badness configuration (JSON)",
            Self::TinymistConfiguration => "Tinymist configuration (JSON)",
            Self::TinymistLanguageServer => "Tinymist (Typst language server)",
            Self::RefreshBinaryStatus => "Refresh binary status",
            Self::BrowseTypstPackages => "Browse Typst packages…",
            Self::PreviewBackend => "Typst preview backend",
            Self::PreviewZoomSnapshot => "Smooth Tinymist zoom",
            Self::PreviewFollowEdits => "Follow Typst edits in preview",
            Self::TexPreviewFollowEdits => "Follow TeX edits in preview",
            Self::ToolchainStatus => "Service status",
            Self::ProjectRoot => "Project root",
            Self::UiScreenshots => "UI screenshots",
        }
    }

    const fn section(self) -> SettingsSection {
        match self {
            Self::Appearance
            | Self::TypstSyntax
            | Self::LightTheme
            | Self::DarkTheme
            | Self::InvertColors
            | Self::HueShift
            | Self::ThemeColors
            | Self::PageTheme
            | Self::DarkImages
            | Self::SourceRevealAnimation
            | Self::PreviewRevealAnimation
            | Self::InterfaceScale
            | Self::TitleBarMenus
            | Self::ToolbarStyle
            | Self::CompactLayoutControls
            | Self::FloatingStatusHistory
            | Self::StatusInput
            | Self::FixedTabWidth
            | Self::UiFont
            | Self::UiFontWeight => SettingsSection::Appearance,
            Self::IndependentDividers
            | Self::EditorEffects
            | Self::WrapLines
            | Self::VimMode
            | Self::VimKeyBindings
            | Self::IndentationGuides
            | Self::LocalUseHighlights
            | Self::TextHighlights
            | Self::LineNumbers
            | Self::StickyContextRows
            | Self::AutoPairDelimiters
            | Self::Indentation
            | Self::GitDiffStyle
            | Self::RainbowBrackets
            | Self::AutoSave
            | Self::AutoSaveDelay
            | Self::ParkInactiveWindows
            | Self::ParkInactiveAfter
            | Self::ExplorerOrder
            | Self::CodeFont
            | Self::CodeFontWeight
            | Self::HoverDelay => SettingsSection::Editor,
            Self::CommentControls => SettingsSection::CommentControls,
            Self::EnglishGrammar
            | Self::HarperDictionary
            | Self::HarperRules
            | Self::HarperCapitalizedNames
            | Self::TexProseRules
            | Self::Ltex
            | Self::LiquidGrammar => SettingsSection::Grammar,
            Self::Downloads => SettingsSection::Resources,
            Self::Autofix | Self::QuickFixKeys | Self::LiquidFix => SettingsSection::Autofixing,
            Self::AsciiPunctuation
            | Self::Handwriting
            | Self::UnicodeWarnings
            | Self::MitexDollars
            | Self::AutoFormatMath => SettingsSection::Writing,
            Self::Snippets => SettingsSection::Snippets,
            Self::Templates => SettingsSection::Templates,
            Self::KeyboardShortcuts => SettingsSection::Shortcuts,
            Self::TypstCompiler
            | Self::MarkdownPreamble
            | Self::TinymistLanguageServer
            | Self::TinymistConfiguration
            | Self::BrowseTypstPackages => SettingsSection::TypstTools,
            Self::TexServices
            | Self::TexNumberHints
            | Self::TexCitationSummaries
            | Self::TexLabelCounts
            | Self::TexResolvedPaths
            | Self::TexLabelPrefixes
            | Self::TexBuildEngine
            | Self::TexFormatter
            | Self::TexDiagnostics
            | Self::EmbeddedTexTools
            | Self::BibtexEditor
            | Self::BiberOptions
            | Self::BiberCache
            | Self::LatexdiffSettings
            | Self::TexlabConfiguration
            | Self::BadnessConfiguration
            | Self::RefreshBinaryStatus
            | Self::ToolchainStatus
            | Self::ProjectRoot
            | Self::UiScreenshots => SettingsSection::TexTools,
            Self::PreviewBackend
            | Self::PreviewZoomSnapshot
            | Self::PreviewFollowEdits
            | Self::TexPreviewFollowEdits
            | Self::PreviewJump => SettingsSection::Preview,
        }
    }

    const fn search_text(self) -> &'static str {
        match self {
            Self::Appearance => {
                "interface system light dark theme mode active translucent transparency blur background opacity"
            }
            Self::TypstSyntax => "colors colours overrides decorations theme",
            Self::LightTheme => "color colour palette import sublime builtin",
            Self::DarkTheme => "color colour palette import sublime builtin",
            Self::InvertColors => "theme transform inverse both themes",
            Self::HueShift => "theme transform degrees both themes color colour",
            Self::ThemeColors => {
                "theme colors colours invert inversion hue shift luminosity lightness brightness contrast saturation reset"
            }
            Self::PageTheme => {
                "document pdf image light dark follow interface effective comfy preview page text"
            }
            Self::DarkImages => {
                "image images invert inversion colors colours dark light page appearance"
            }
            Self::SourceRevealAnimation => {
                "source navigation jump reveal animation effects rings pulse spotlight duration size"
            }
            Self::PreviewRevealAnimation => {
                "preview navigation jump reveal animation effects rings pulse spotlight duration size"
            }
            Self::EditorEffects => {
                "editor typing particles copy cut paste comment undo redo delete newline indent sparks effects animation density style weapon explosion shotgun flamethrower railgun plasma smoke embers lingering afterburner cursor movement trail jet ribbon stardust ripple scale change size same all shake flash glow per action"
            }
            Self::WrapLines => "editor soft wrapping word wrap",
            Self::VimMode => "vim modal editing normal insert visual",
            Self::VimKeyBindings => "vim remap mappings key shortcuts",
            Self::IndependentDividers => {
                "resize explorer code preview independent panel drag border width"
            }
            Self::IndentationGuides => "editor indent guide character tree lines whitespace",
            Self::LocalUseHighlights => {
                "editor use reference call local definition declaration let macro renewcommand redefined highlight"
            }
            Self::TextHighlights => {
                "editor literal match TODO FIXME custom style text foreground background weight italic underline"
            }
            Self::LineNumbers => "editor gutter",
            Self::StickyContextRows => {
                "editor typst tex latex headings scopes sections environments breadcrumbs"
            }
            Self::Handwriting => {
                "drawing symbol recognizer detexify detypify model engine typst names unicode insertion"
            }
            Self::EnglishGrammar => {
                "writing proofreading spelling grammar english harper offline tex typst language dialect british american UK US auto"
            }
            Self::HarperDictionary => {
                "ltex harper spelling personal custom dictionary accepted words mathematics names word list add word ignore typo whitelist vocabulary"
            }
            Self::HarperRules => {
                "harper grammar spelling rule overrides style quiet profile configuration JSON long sentences hedging comma typography"
            }
            Self::LiquidGrammar => {
                "liquid local selected text selection grammar model machine learning native onnx threads cache input filtering placeholder math code links formatted emph strong textbf"
            }
            Self::QuickFixKeys => {
                "tex autofix quick fix menu numbers digits letters keybindings shortcuts remap swap math define extract command"
            }
            Self::Downloads => {
                "download downloaded resources remove uninstall delete model files liquid foundation LFM3 fix grammar LTeX Java GitHub CLI Typst packages Biber cache storage disk space"
            }
            Self::Autofix => {
                "autofix automatic fix fixes repair TeX latex quick fix document enabled rules diagnostic ref eqref nbsp nonbreaking space tilde shortcut undo on save saving manual autosave auto save LTeX+ unambiguous corrections spelling capitalization spacing punctuation grammar wording exclude rules"
            }
            Self::LiquidFix => {
                "liquid foundation model LFM LFM3 local AI fix fixes suggest suggestion diagnostic error replacement install download review diff threads cache"
            }
            Self::TexProseRules => {
                "tex prose arguments command macro environment grammar harper liquid footnote identifier filename"
            }
            Self::Ltex => {
                "ltex languagetool latex tex typst grammar spelling language server checker binary arguments environment configuration Java idle timeout memory check journal fields in BibTeX journaltitle abbreviation"
            }
            Self::HarperCapitalizedNames => {
                "harper spelling ignore proper names uppercase camelcase PascalCase capitalized names"
            }
            Self::UnicodeWarnings => {
                "unicode invisible characters confusable zero-width cjk lookalikes"
            }
            Self::Indentation => "editor indent tab spaces width",
            Self::CommentControls => {
                "editor comments both shared formatting format formatter fmt diagnostics diagnostic diag suppress exclusion disable enable silence pause resume ignore off on ttt custom markers region block TeX Typst"
            }
            Self::AsciiPunctuation => {
                "editor cjk chinese japanese full width punctuation period keyboard input ascii conversion"
            }
            Self::AutoPairDelimiters => {
                "editor typst tex latex automatic pairing brackets quotes dollar backspace matching"
            }
            Self::Snippets => {
                "snippets suggestions defaults math text tabstop linked fields completion prefix"
            }
            Self::Templates => "new from template article letter notes source starting document",
            Self::MitexDollars => {
                "mitex latex tex dollar inline display block math package version translation"
            }
            Self::AutoFormatMath => {
                "automatic formatting format fmt math inline display conversion formula typst tex"
            }
            Self::GitDiffStyle => {
                "git diff changes hunk unified single column side by side double column compare revisions layout"
            }
            Self::RainbowBrackets => {
                "editor typst tex latex color colour palettes cycles nesting parentheses square braces mixed math"
            }
            Self::AutoSave => "editor autosave automatic save",
            Self::AutoSaveDelay => "editor autosave automatic save milliseconds timing",
            Self::ParkInactiveWindows => {
                "background unfocused idle parking sleep freeze suspend snapshots performance"
            }
            Self::ParkInactiveAfter => {
                "background inactive unfocused windows parking idle delay timeout seconds"
            }
            Self::KeyboardShortcuts => "editor keys bindings configurable commands",
            Self::ExplorerOrder => {
                "explorer panels reorder move arrange sidebar files git contents outline subfiles symbols packages tags labels references undo history draw symbol"
            }
            Self::InterfaceScale => "editor ui zoom percent size",
            Self::TitleBarMenus => "editor titlebar file edit view chrome",
            Self::ToolbarStyle => "toolbar icons text labels find pause resume compile settings",
            Self::CompactLayoutControls => {
                "toolbar layout menu separate buttons old explorer code split preview bottom panel"
            }
            Self::StatusInput => "log user action keyboard mouse command notifications",
            Self::FloatingStatusHistory => {
                "status bar messages notifications overlay fade fading chat log floating lines rows maximum opacity transparency hold seconds duration rise movement"
            }
            Self::FixedTabWidth => "editor tabs documents fixed width size equal drag reorder",
            Self::UiFont => "editor interface family system choose",
            Self::UiFontWeight => "editor interface bold variable",
            Self::CodeFont => "editor source monospace family choose",
            Self::CodeFontWeight => "editor source monospace bold variable",
            Self::PreviewJump => {
                "editor source sync tex synctex click double modifier seek inverse PDF reader reading low memory pause 60 minutes preview → source gesture typst"
            }
            Self::HoverDelay => "editor tooltip wait milliseconds timing",
            Self::TypstCompiler => "tools binary custom bundled path",
            Self::MarkdownPreamble => {
                "tools .md commonmark compile compiler pdf export typst style typography header template cmarker"
            }
            Self::TexServices => "latex toolchain binaries executables paths dependencies",
            Self::TexNumberHints => {
                r"latex ref eqref refs eqrefs labels \ref \eqref \label numbering numbers hints inlay inline on hover equation reference"
            }
            Self::TexCitationSummaries => {
                "latex bibliography bibtex biblatex cite author year inline inlay hints"
            }
            Self::TexLabelCounts => "latex labels references usage count unused inline inlay hints",
            Self::TexResolvedPaths => {
                "latex input include subfile includegraphics imported files inline inlay hints"
            }
            Self::TexLabelPrefixes => {
                "latex automatic generated add label prefixes counter keys naming theorem lemma section figure tab eq thm sec"
            }
            Self::TexBuildEngine => {
                "latex build compile compiler renderer Tectonic pdfLaTeX XeLaTeX LuaLaTeX MacTeX texlive latexmk direct driver bibliography bin cached packages"
            }
            Self::TexFormatter => {
                "latex tex-fmt texfmt Badness formatting format indentation beautify pretty print disable wrap column width 80 line breaks align ampersand & first column threshold hanging indent row endings padding git diff"
            }
            Self::TexDiagnostics => {
                "latex warnings errors lint linting TexLab language server LSP Badness checks underfull box cosmetic suppress diagnostics completion hover SyncTeX"
            }
            Self::EmbeddedTexTools => {
                "latex typst miTeX mixed embedded math dollars check diagnostics formatting formatter disable embedded tex"
            }
            Self::BibtexEditor => {
                ".bib latex bibliography references citation keys formatter formatting format manual save syntax checks lint sort entries fields order"
            }
            Self::BiberOptions => {
                "latex biblatex bibliography version compatibility biber binary executable arguments path"
            }
            Self::BiberCache => {
                "latex biblatex bibliography biber reset remove invalid incompatible cache"
            }
            Self::LatexdiffSettings => {
                "latex comparison diff markup additions deletions revision highlighting"
            }
            Self::TexlabConfiguration => {
                "latex texlab language server diagnostics texlab ignored codes suppress diagnostics configuration override JSON"
            }
            Self::BadnessConfiguration => {
                "latex badness lint diagnostics linting ignored codes suppress diagnostics line width indent configuration override JSON"
            }
            Self::TinymistLanguageServer => {
                "tools typst binary lsp custom bundled path completion hover diagnostics"
            }
            Self::TinymistConfiguration => {
                "tools typst lsp configuration JSON formatter print width formatterProseWrap indent wrapping inputs typstExtraArgs lint export server overrides"
            }
            Self::RefreshBinaryStatus => "tools rescan reload",
            Self::BrowseTypstPackages => "tools package manager registry installed published",
            Self::PreviewBackend => {
                "pdf pdfium tinymist partial experimental buffered preview retry render renderer pdf viewer live"
            }
            Self::PreviewZoomSnapshot => {
                "cached viewport screenshot bitmap image scale zoom sharp render"
            }
            Self::PreviewFollowEdits => "automatic scroll jump sync source typing changes",
            Self::TexPreviewFollowEdits => {
                "latex automatic scroll position keep preserve jump sync synctex source typing changes recompilation"
            }
            Self::ToolchainStatus => "tools typst tinymist lsp vector watcher pdf syntax ready",
            Self::ProjectRoot => "workspace folder directory path",
            Self::UiScreenshots => "capture png main settings both output directory",
        }
    }
}

#[cfg(test)]
fn settings_search_results(query: &str) -> Vec<SettingsTarget> {
    settings_navigation::search(query)
}

fn take_settings_scroll_target(
    pending: &mut Option<SettingsTarget>,
    rendered: SettingsTarget,
) -> bool {
    if *pending != Some(rendered) {
        return false;
    }
    *pending = None;
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsDestination {
    Current,
    Help,
    Target(SettingsTarget),
}

pub struct EditorApp {
    tabs: tabs::Tabs,
    lifecycle: DocumentLifecycle,
    background_activity: BackgroundActivity,
    reading: reading_mode::State,
    history_run: history_run::State,
    parked_source: parked_surface::State,
    parked_source_status: Option<parked_panes::SourceStatus>,
    parked_explorer: parked_surface::State,
    parked_terminal: parked_surface::State,
    parked_presentation_revision: u64,
    process_close: Option<DocumentKey>,
    highlighter: SyntaxHighlighter,
    source_rows: editor_layout::RowIndex,
    auto_pair_syntax: crate::auto_pairs::PairSyntax,
    auto_pair_input: crate::auto_pairs::provisional::State,
    vim_editor: vim_editor::Editor,
    guide_levels: crate::editor_decoration::GuideLevels,
    generic_highlighter: GenericSyntaxHighlighter,

    compiler: Compiler,
    asset_loader: AssetLoader,
    asset_preview: PreviewController,
    asset_token: crate::asset::AssetToken,
    asset_thumbnail_loader: AssetThumbnailLoader,
    asset_thumbnail_token: crate::asset::ThumbnailToken,
    asset_hover: Option<AssetHoverState>,
    pending_asset_page: Option<usize>,
    compile_deadline: Option<Instant>,
    preview_follow: preview_follow::PreviewFollow,
    compilation_paused: bool,
    preview: PreviewController,
    editor_data: EditorDerivedData,

    view_mode: ViewMode,
    explorer: ExplorerPanelState,
    activity: activity_panel::ActivityTracking,
    bottom_panel: BottomPanel,
    problems: problems::State,
    diagnostic_regions: diagnostic_regions::State,
    overleaf: overleaf::State,
    terminal: TerminalTabs,
    settings_visible: bool,
    settings_open_request: Option<SettingsDestination>,
    settings_window: Arc<std::sync::Mutex<SettingsWindow>>,
    snippet_window: Arc<std::sync::Mutex<snippet_window::SnippetWindow>>,
    snippets_visible: bool,
    retain_settings_viewport: bool,
    shortcut_editor_visible: bool,
    shortcut_editor: ShortcutEditorState,
    pending_widget_paste: Option<PendingWidgetPaste>,
    typst_overrides_visible: bool,
    typst_overrides_dark: bool,
    settings: AppSettings,
    pending_settings: Option<AppSettings>,
    imported_theme: Option<ImportedTheme>,
    presentation: AppliedPresentation,
    theme_override: Option<CaptureThemeProfile>,
    window_theme: Option<ColorThemeChoice>,
    window_theme_scope: Option<window_theme::ThemeScope>,
    font_configuration: theme::FontConfiguration,
    font_catalog: FontCatalog,
    font_catalog_revision: u64,
    font_catalog_scan: LatestJob<(PathBuf, FontCatalog)>,
    font_catalog_root: PathBuf,
    packages_visible: bool,
    package_query: String,
    package_filter: PackageFilter,
    package_catalog: Option<PackageCatalogLoad>,
    package_catalog_job: LatestJob<PackageCatalogLoad>,
    tool_refresh_requested: bool,
    typst_tool: ToolResolution,
    tinymist_tool: ToolResolution,
    tex_tools: crate::tex::tools::TexTools,
    tex_service: crate::tex::TexService,
    tex_parked_document: Option<DocumentKey>,
    tex_magic: tex_magic::State,
    tex_diagnostics: [Vec<Diagnostic>; 2],
    bibliography: bibliography::State,
    local_formatting: local_formatting::State,
    disk_preview: disk_preview::State,
    history_restore: history_restore::State,
    writing: writing::WritingState,
    ltex: ltex::LtexState,
    liquid: liquid::State,
    diagnostic_fix: diagnostic_fix::State,
    tex_refactor: tex_refactor::State,
    autofix: autofix::State,
    template_picker: Option<usize>,
    encoding_import: Option<encoding_import::EncodingImport>,
    capabilities: CapabilityCache,
    workspace_root: PathBuf,
    tracking: folder_tracking::Tracking,
    git: crate::git::GitPanel,
    git_setup: git_setup::State,
    // The default Git section should be visible even if an older session
    // persisted it as collapsed. Opening Git from the command menu uses the
    // same one-shot reveal, preserving subsequent user choice.
    git_editor: crate::git::editor::GitEditorState,
    git_hunk_job: crate::worker::ExclusiveJob<String>,
    pending_hunk_popup: Option<git_actions::PendingHunkPopup>,
    pending_git_file_diff: Option<DocumentKey>,
    pending_git_file_origin: Option<DocumentKey>,
    document_diff: Option<crate::git::editor::document_diff::DocumentDiff>,
    workspace_chooser_visible: bool,
    workspace_creation: workspace_creation::State,
    workspace_switch: workspace_switch::State,
    demo: demo::State,
    workspace_history_removals: Vec<PathBuf>,
    workspace: Option<WorkspaceTree>,
    workspace_error: Option<String>,
    file_import: crate::worker::ExclusiveJob<FileImportResult>,
    pending_workspace_dialog: Option<(PathBuf, RenameDialog)>,
    queued_file_drops: VecDeque<PendingFileDrop>,
    package_uninstall: crate::worker::ExclusiveJob<String>,
    workspace_service: WorkspaceClient,
    project_index: ProjectIndex,
    project_index_deadline: tiptoptyp_core::scheduling::Debounce<Instant>,
    project_index_job: ProjectIndexClient,
    captures: CaptureController,
    snapshot_scene: Option<UiSnapshotScene>,
    qa: QaSession,
    window_host: EditorWindowHost,
    owned_children: owned_child::OwnedChildren,
    pending_window_requests: VecDeque<EditorWindowRequest>,
    queued_native_menu_commands: NativeMenuCommandQueue,
    queued_open_requests: VecDeque<PathBuf>,

    find_bar: FindBarState,
    pending_editor_selection: Option<EditorSelection>,
    editor_attention: Option<EditorAttention>,
    editor_hover: Option<EditorHoverState>,
    next_editor_hover_token: u64,
    tooltip_request: Option<TooltipRequest>,
    editor_completion: Option<EditorCompletionState>,
    snippet_session: Option<crate::snippets::Session>,
    symbol_drawing: crate::handwriting::Drawing,
    embedded_tex: Option<crate::embedded_tex::Projection>,
    next_editor_completion_token: u64,
    last_editor_caret: Option<EditorCaretState>,
    formatting: formatting::State,
    diagnostic_tooltip: Option<DiagnosticTooltipOverlay>,
    app_popup: Option<AppPopup>,
    #[cfg(any(target_os = "macos", target_os = "windows", test))]
    pending_web_preview_menu: Option<preview_jump::WebMenuRequest>,
    command_palette: command_palette::State,
    command_palette_origin: Option<palette_actions::Origin>,
    command_palette_edit_events: Vec<egui::Event>,
    app_popup_generation: u64,
    app_popup_focus: PopupFocus,
    /// Selection stashed when a right press lands inside it. egui collapses
    /// the caret on any press, so the click frame restores this instead.
    secondary_press_guard: Option<CCursorRange>,
    pending_app_popup_action: Option<AppPopupAction>,
    document_workflow: DocumentWorkflow,
    pending_print: Option<pdf_print::Request>,
    local_save: saves::State,
    rename_dialog: Option<RenameDialog>,
    rename_overlay_focus: ModalFocus,
    latexdiff: Option<latexdiff::Dialog>,
    tex_documentation: Option<tex_documentation::Dialog>,
    citation: Option<citation::Dialog>,
    biber_cache: tex_actions::BiberCache,
    version_history: Option<version_history::Dialog>,
    history_diff: Option<history_diff::Review>,
    table_editor: Option<TableEditorDialog>,
    table_samples: table_samples::Job,
    table_edit_events: Vec<egui::Event>,

    pending_tool_picker: Option<PendingDialog<ToolPickerTarget>>,
    notice: Option<Notice>,
    recent_action: Option<RecentAction>,
    status_input: Option<String>,
    status_log: VecDeque<StatusLogEntry>,
    status_overlay: status_overlay::Overlay,
    recorded_status: Option<PreviewStatus>,
    recorded_notice: Option<Notice>,
    external_file_stamp: Option<ExternalFileStamp>,
    external_file_change_notice: Option<ExternalFileObservation>,
    last_title: String,

    tinymist: TinymistSidecar,
    tinymist_sync: crate::tinymist_sync::Coordinator,

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    native_window_parent: Option<crate::native_window::NativeWindowHandle>,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    webview: Option<wry::WebView>,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    webview_url: Option<String>,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    webview_parent: Option<egui::ViewportId>,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    webview_reload_pending: bool,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    webview_navigation: Option<Arc<Mutex<PreviewNavigationContext>>>,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    webview_applied: Option<native_views::WebviewAppliedState>,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    web_hover: pdfium_view::WebHover,
    web_link_sender: mpsc::Sender<String>,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    web_action_sender: mpsc::Sender<String>,
    pdfium_preview: pdfium_view::PdfiumView,
    pdfium_asset: pdfium_view::PdfiumView,
    preview_controls: preview_controls::Controls,
    synctex: synctex::State,
    web_link_receiver: mpsc::Receiver<String>,
    web_action_receiver: mpsc::Receiver<String>,
    web_search_query: String,
    web_search_offset: usize,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    webview_style: Option<native_views::WebviewStyle>,
    #[cfg(target_os = "macos")]
    webview_snapshot: crate::preview_zoom_snapshot::CaptureState,
    browser_launch: Option<mpsc::Receiver<Result<String, String>>>,
    browser_repaint: crate::worker::RepaintTarget,
}

impl EditorApp {
    pub fn new(
        context: &eframe::CreationContext<'_>,
        initial_path: Option<PathBuf>,
        captures: CaptureController,
        theme_override: Option<CaptureThemeProfile>,
        snapshot_scene: Option<UiSnapshotScene>,
    ) -> Result<Self, crate::settings::SettingsLoadError> {
        crate::startup::construct(context.storage, |settings| {
            Self::new_session(
                &context.egui_ctx,
                egui::ViewportId::ROOT,
                initial_path,
                captures,
                theme_override,
                snapshot_scene,
                settings,
                EditorWindowHost::Root,
                DocumentLifecycle::Active,
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn new_session(
        context: &egui::Context,
        viewport: egui::ViewportId,
        initial_path: Option<PathBuf>,
        captures: CaptureController,
        theme_override: Option<CaptureThemeProfile>,
        snapshot_scene: Option<UiSnapshotScene>,
        mut settings: AppSettings,
        window_host: EditorWindowHost,
        lifecycle: DocumentLifecycle,
    ) -> Self {
        // Plugins are registered once per context, shared by all document sessions.
        context.add_plugin(crate::viewport_fonts::ViewportLayouts::default());
        settings.validate().unwrap_or_else(|error| {
            panic!("Invalid settings at document-session construction: {error}")
        });
        if snapshot_scene.is_some() && captures.has_pending() {
            settings.preview_preference = PreviewPreference::Pdfium;
        }
        if snapshot_scene.is_some() {
            settings.ui_font_weight = DEFAULT_UI_FONT_WEIGHT;
            settings.code_font_weight = DEFAULT_UI_FONT_WEIGHT;
            settings.explorer_order = ExplorerOrder::default();
            settings.rainbow_brackets = crate::rainbow::RainbowBrackets::default();
        }
        let invalid_initial_path = initial_path
            .as_ref()
            .filter(|path| !path.is_file() && !path.is_dir())
            .cloned();
        let working_directory = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let initial_workspace =
            resolve_initial_workspace(&settings, initial_path.as_deref(), &working_directory);
        let workspace_root = initial_workspace.root;
        let initial_document = initial_workspace.document;
        if invalid_initial_path.is_none()
            && !overleaf::reopen::managed_cache(&settings, &workspace_root)
            && overleaf::reopen::known_project_for_path(&settings, &workspace_root).is_none()
        {
            settings.remember_workspace(&workspace_root);
        }
        let scoped = scoped_theme_choice(&settings, &workspace_root, None);
        let applied_theme_request = scoped_theme_request(
            &settings,
            context.system_theme(),
            theme_override.as_ref(),
            scoped,
        );
        let (active_theme, initial_theme_error) =
            load_active_theme_or_fallback(&applied_theme_request);
        let presentation = AppliedPresentation::new(ResolvedPresentationRequest::resolve(
            &settings,
            applied_theme_request,
            0,
        ));
        let typst_tool = resolve_tool(ToolKind::Typst, &settings.typst);
        let tinymist_tool = resolve_tool(ToolKind::Tinymist, &settings.tinymist);
        let tex_tools = crate::tex::tools::TexTools::resolve(&settings.tex);
        let capabilities = CapabilityCache::discover();
        context.options_mut(|options| {
            options.zoom_with_keyboard = false;
            options.sync_window_theme = true;
            options.fallback_theme = egui::Theme::Dark;
        });
        let font_configuration = theme::configure_editor_fonts(
            context,
            theme::FontRequest {
                fallback_path: settings.ui_font_path.as_deref().map(Path::new),
                fallback_face_index: settings.ui_font_face_index,
                ..Default::default()
            },
            theme::FontRequest {
                fallback_path: settings.code_font_path.as_deref().map(Path::new),
                fallback_face_index: settings.code_font_face_index,
                ..Default::default()
            },
            settings.ui_font_monospace,
            settings.ui_font_weight,
            settings.code_font_weight,
            None,
        );
        apply_ui_scale(context, settings.ui_scale_percent);
        theme::publish_window_appearance(
            context,
            viewport,
            active_theme_preference(
                settings.interface_theme,
                theme_override.is_some() || scoped.is_some(),
                active_theme.dark_mode,
            ),
            active_theme.dark_mode,
            active_theme.palette,
            font_configuration.weighted_ui_loaded,
        );
        if viewport == context.viewport_id()
            && let Some(appearance) = theme::window_appearance_for(context, viewport)
        {
            theme::activate_window_appearance(context, &appearance);
        }
        let active_interface_theme = if active_theme.dark_mode {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };
        let preview_dark =
            settings.document_theme.resolve(active_interface_theme) == egui::Theme::Dark;
        let (web_link_sender, web_link_receiver) = mpsc::channel();
        let (_web_action_sender, web_action_receiver) = mpsc::channel();

        let mut generic_highlighter = GenericSyntaxHighlighter::default();
        generic_highlighter.set_custom_theme(Some(active_theme.syntect_theme.clone()));
        let mut highlighter = SyntaxHighlighter::default();
        highlighter.set_styles(ResolvedTypstStyles::resolve(
            theme::syntax_palette_from_semantic(active_theme.palette),
            Some(&active_theme.syntect_theme),
            settings.typst_overrides.for_dark(active_theme.dark_mode),
        ));
        let owner = tiptoptyp_core::document::WindowSessionId::new(viewport.0.value());
        let mut app = Self {
            tabs: tabs::Tabs::new(
                initial_document.is_some() && snapshot_scene.is_none(),
                DocumentSession::new(
                    owner,
                    if snapshot_scene.is_some() {
                        demo::SOURCE
                    } else {
                        ""
                    },
                    DocumentKind::Typst,
                ),
                workspace_root.clone(),
            ),
            lifecycle,
            background_activity: BackgroundActivity::default(),
            reading: Default::default(),
            history_run: Default::default(),
            parked_source: parked_surface::State::default(),
            parked_source_status: None,
            parked_explorer: parked_surface::State::default(),
            parked_terminal: parked_surface::State::default(),
            parked_presentation_revision: 0,
            process_close: None,
            highlighter,
            source_rows: Default::default(),
            auto_pair_syntax: crate::auto_pairs::PairSyntax::default(),
            auto_pair_input: crate::auto_pairs::provisional::State::default(),
            vim_editor: vim_editor::Editor::default(),
            guide_levels: crate::editor_decoration::GuideLevels::default(),
            generic_highlighter,
            compiler: Compiler::new(crate::worker::RepaintTarget::new(context, viewport)),
            asset_loader: AssetLoader::new(crate::worker::RepaintTarget::new(context, viewport)),
            asset_preview: PreviewController::new(false, PreviewPreference::Pdfium),
            asset_token: Default::default(),
            asset_thumbnail_loader: AssetThumbnailLoader::new(crate::worker::RepaintTarget::new(
                context, viewport,
            )),
            asset_thumbnail_token: Default::default(),
            asset_hover: None,
            pending_asset_page: None,
            compile_deadline: lifecycle.allows_document_work().then(Instant::now),
            preview_follow: preview_follow::PreviewFollow::default(),
            compilation_paused: false,
            preview: PreviewController::new(preview_dark, settings.preview_preference),
            editor_data: EditorDerivedData::default(),
            view_mode: ViewMode::Split,
            explorer: ExplorerPanelState::default(),
            activity: Default::default(),
            bottom_panel: BottomPanel::default(),
            problems: Default::default(),
            diagnostic_regions: Default::default(),
            overleaf: Default::default(),
            terminal: TerminalTabs::default(),
            settings_visible: false,
            settings_open_request: None,
            settings_window: Arc::default(),
            snippet_window: Arc::default(),
            snippets_visible: false,
            retain_settings_viewport: false,
            shortcut_editor_visible: false,
            shortcut_editor: ShortcutEditorState::default(),
            pending_widget_paste: None,
            typst_overrides_visible: false,
            typst_overrides_dark: active_theme.dark_mode,
            settings: settings.clone(),
            pending_settings: None,
            imported_theme: Some(active_theme),
            presentation,
            theme_override,
            window_theme: None,
            window_theme_scope: None,
            font_configuration,
            font_catalog: FontCatalog::default(),
            font_catalog_revision: 0,
            font_catalog_scan: LatestJob::default(),
            font_catalog_root: workspace_root.clone(),
            packages_visible: false,
            package_query: String::new(),
            package_filter: PackageFilter::All,
            package_catalog: None,
            package_catalog_job: LatestJob::default(),
            tool_refresh_requested: false,
            typst_tool,
            tinymist_tool,
            tex_tools,
            tex_service: Default::default(),
            tex_parked_document: None,
            tex_magic: Default::default(),
            tex_diagnostics: Default::default(),
            bibliography: Default::default(),
            local_formatting: Default::default(),
            disk_preview: Default::default(),
            history_restore: Default::default(),
            writing: Default::default(),
            ltex: Default::default(),
            liquid: Default::default(),
            diagnostic_fix: Default::default(),
            tex_refactor: Default::default(),
            autofix: Default::default(),
            template_picker: None,
            encoding_import: None,
            capabilities,
            workspace_root,
            tracking: Default::default(),
            git: crate::git::GitPanel::default(),
            git_setup: Default::default(),
            git_editor: crate::git::editor::GitEditorState::default(),
            git_hunk_job: Default::default(),
            pending_hunk_popup: None,
            pending_git_file_diff: None,
            pending_git_file_origin: None,
            document_diff: None,
            workspace_chooser_visible: false,
            workspace_creation: Default::default(),
            workspace_switch: Default::default(),
            demo: Default::default(),
            workspace_history_removals: Vec::new(),
            workspace: None,
            workspace_error: None,
            file_import: Default::default(),
            pending_workspace_dialog: None,
            queued_file_drops: VecDeque::new(),
            package_uninstall: Default::default(),
            workspace_service: WorkspaceClient::new(
                owner,
                crate::worker::RepaintTarget::new(context, viewport),
            ),
            project_index: ProjectIndex::default(),
            project_index_deadline: if lifecycle.allows_document_work() {
                tiptoptyp_core::scheduling::Debounce::at(Instant::now())
            } else {
                Default::default()
            },
            project_index_job: ProjectIndexClient::new(owner),
            captures,
            snapshot_scene,
            qa: QaSession::default(),
            window_host,
            owned_children: Default::default(),
            pending_window_requests: VecDeque::new(),
            queued_native_menu_commands: NativeMenuCommandQueue::default(),
            queued_open_requests: VecDeque::new(),
            find_bar: FindBarState::default(),
            pending_editor_selection: None,
            editor_attention: None,
            editor_hover: None,
            next_editor_hover_token: 1,
            tooltip_request: None,
            editor_completion: None,
            snippet_session: None,
            symbol_drawing: Default::default(),
            embedded_tex: None,
            next_editor_completion_token: 1,
            last_editor_caret: None,
            formatting: formatting::State::Idle,
            diagnostic_tooltip: None,
            app_popup: None,
            #[cfg(any(target_os = "macos", target_os = "windows", test))]
            pending_web_preview_menu: None,
            command_palette: Default::default(),
            command_palette_origin: None,
            command_palette_edit_events: Vec::new(),
            app_popup_generation: 0,
            app_popup_focus: PopupFocus::default(),
            secondary_press_guard: None,
            pending_app_popup_action: None,
            document_workflow: DocumentWorkflow::default(),
            pending_print: None,
            local_save: Default::default(),
            rename_dialog: None,
            rename_overlay_focus: ModalFocus::default(),
            latexdiff: None,
            tex_documentation: None,
            citation: None,
            biber_cache: Default::default(),
            version_history: None,
            history_diff: None,
            table_editor: None,
            table_samples: Default::default(),
            table_edit_events: Vec::new(),
            pending_tool_picker: None,
            notice: None,
            recent_action: None,
            status_input: None,
            status_log: VecDeque::new(),
            status_overlay: status_overlay::Overlay::default(),
            recorded_status: None,
            recorded_notice: None,
            external_file_stamp: None,
            external_file_change_notice: None,
            last_title: String::new(),
            tinymist: TinymistSidecar::new(crate::worker::RepaintTarget::new(context, viewport)),
            tinymist_sync: Default::default(),
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            native_window_parent: None,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            webview: None,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            webview_url: None,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            webview_parent: None,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            webview_reload_pending: false,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            webview_navigation: None,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            webview_applied: None,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            web_hover: Default::default(),
            web_link_sender,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            web_action_sender: _web_action_sender,
            pdfium_preview: pdfium_view::PdfiumView::default(),
            pdfium_asset: pdfium_view::PdfiumView::default(),
            preview_controls: Default::default(),
            synctex: Default::default(),
            web_link_receiver,
            web_action_receiver,
            web_search_query: String::new(),
            web_search_offset: 0,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            webview_style: None,
            #[cfg(target_os = "macos")]
            webview_snapshot: Default::default(),
            browser_launch: None,
            browser_repaint: crate::worker::RepaintTarget::new(context, viewport),
        };

        if let Some(error) = initial_theme_error {
            app.notice = Some(Notice {
                message: error,
                kind: NoticeKind::Error,
            });
        }
        app.overleaf.context = Some(context.clone());
        app.prune_overleaf_workspace_history();
        if app.snapshot_scene.is_none() {
            app.empty_workspace(context);
        }
        if let Some(path) = invalid_initial_path.as_ref()
            && !app.intercept_overleaf_path(path, context)
        {
            app.notice = Some(Notice {
                message: format!("{} does not exist", canonical_or_absolute(path).display()),
                kind: NoticeKind::Error,
            });
        }

        if app.snapshot_scene.is_none() {
            if let Some(path) = initial_document {
                app.open_tab_path(path, context);
            } else {
                // A folder can be an Overleaf working copy. Keep the workspace
                // empty while its descriptor and authoritative server are read.
                if invalid_initial_path.is_none() {
                    app.intercept_overleaf_path(&app.workspace_root.clone(), context);
                }
                app.refresh_workspace();
            }
        } else if let Some(path) = initial_document {
            if !app.load_path(path) {
                app.reset_document_services();
                app.schedule_compile_now();
            }
        } else {
            app.reset_document_services();
        }
        if app.snapshot_scene.is_some() {
            // Snapshot scenes must not depend on how quickly the host font
            // directories can be traversed. A compact catalog also keeps the
            // font-selector scene useful and deterministic.
            app.font_catalog = FontCatalog::snapshot_fixture();
            app.font_catalog_revision = app.font_catalog_revision.wrapping_add(1);
            app.font_catalog_root = app.project_root();
        } else {
            app.request_font_catalog_scan(context);
            app.track_folders();
            app.tracking.history_changed = true;
        }
        app
    }

    pub(crate) fn new_secondary(
        context: &egui::Context,
        viewport: egui::ViewportId,
        request: EditorWindowRequest,
        settings: AppSettings,
        captures: CaptureController,
    ) -> Self {
        let initial_path = match request {
            EditorWindowRequest::New { workspace_root } => workspace_root,
            EditorWindowRequest::Open(path) => path,
        };
        Self::new_session(
            context,
            viewport,
            Some(initial_path),
            captures,
            None,
            None,
            settings,
            EditorWindowHost::Secondary,
            DocumentLifecycle::Active,
        )
    }

    #[cfg(test)]
    pub(crate) fn dormant_for_tests(context: &egui::Context, root: PathBuf) -> Self {
        Self::dormant_window_for_tests(context, root, egui::ViewportId::ROOT)
    }

    #[cfg(test)]
    pub(crate) fn dormant_window_for_tests(
        context: &egui::Context,
        root: PathBuf,
        viewport: egui::ViewportId,
    ) -> Self {
        Self::new_session(
            context,
            viewport,
            Some(root),
            CaptureController::disabled_for_tests(),
            None,
            Some(UiSnapshotScene::Main),
            AppSettings::default(),
            if viewport == egui::ViewportId::ROOT {
                EditorWindowHost::Root
            } else {
                EditorWindowHost::Secondary
            },
            DocumentLifecycle::Dormant,
        )
    }

    /// Assign a process-level native menu command to this document session.
    /// It is deliberately executed later from `ui_in_window`, where `context`
    /// belongs to this session's viewport and therefore owns its TextEditState.
    pub(crate) fn enqueue_native_menu_command(&mut self, command: AppCommand) {
        self.queued_native_menu_commands.push(command);
    }

    pub(crate) fn settings_snapshot(&self) -> AppSettings {
        self.pending_settings
            .as_ref()
            .unwrap_or(&self.settings)
            .clone()
    }

    pub(crate) fn report_settings_persistence_error(&mut self, error: String) {
        let message = format!("Could not save settings: {error}");
        if self
            .notice
            .as_ref()
            .is_some_and(|notice| notice.message == message)
        {
            return;
        }
        self.notice = Some(Notice {
            message,
            kind: NoticeKind::Error,
        });
        self.record_notice_transition();
        self.browser_repaint.request_repaint();
    }

    pub(crate) fn document_path_for_profile(&self) -> PathBuf {
        self.document()
            .path()
            .clone()
            .expect("profiling uses a saved fixture")
    }

    pub(crate) fn native_command_enabled(&self, command: AppCommand) -> bool {
        if self.snippets_visible && self.snippet_window.lock().unwrap().focused {
            return snippet_window::accepts_native_command(command);
        }
        if self.overleaf_source_locked()
            && source_mutating_command(command)
            && !settings_window::is_widget_edit_command(command)
        {
            return false;
        }
        if self.tabs.is_empty() {
            let terminal_search = self.bottom_panel.selected() == Some(PanelTab::Terminal)
                && !self.terminal.is_off()
                && matches!(command, AppCommand::Find | AppCommand::FindReplace);
            return terminal_search || workspace_view::empty_workspace_command(command);
        }
        match command_spec(command).requirement {
            CommandRequirement::Always => true,
            CommandRequirement::NewTable => {
                self.document().kind().is_typst_or_tex() && self.table_editor.is_none()
            }
            CommandRequirement::EditTable => {
                self.table_editor.is_none()
                    && self
                        .editor_data
                        .cached_table_at_cursor(self.document().key())
                        .is_some()
            }
            CommandRequirement::SavedDocument => self
                .document()
                .path()
                .as_ref()
                .is_some_and(|path| !self.is_overleaf_path(path)),
            CommandRequirement::LocalVersions => {
                crate::file_versions::AVAILABLE
                    && self.document().path().is_some()
                    && self.document().kind().is_editable()
            }
            // Undo/redo history is viewport-local egui state. Keep these menu
            // items enabled so the active viewport can make the final choice.
            CommandRequirement::Undo | CommandRequirement::Redo => true,
            CommandRequirement::UndoVersions => {
                !self.source_edit_blocked()
                    && self.document().kind().is_editable()
                    && self.document().history_entries().nth(1).is_some()
            }
            CommandRequirement::RedoAlternate => {
                self.document().has_alternate_redo() && !self.source_edit_blocked()
            }
            CommandRequirement::TypesettingDocument => self.can_format_document(),
            CommandRequirement::AutofixDocument => {
                (self.document().kind() == DocumentKind::Tex
                    || (self.settings.autofix_ltex && self.ltex.active()))
                    && !self.source_edit_blocked()
                    && !self.document_flow_busy()
                    && !self.autofix.busy()
            }
            CommandRequirement::TexQuickFix => self.tex_quick_fix_available(),
            CommandRequirement::TexFileRefactor => self.tex_file_refactor_available(),
            CommandRequirement::SourcePreview => self.source_preview_available(),
            CommandRequirement::PrintablePdf => self.print_pdf_available(),
            CommandRequirement::InteractivePreview => {
                (self.document().kind().is_typst() && self.interactive_preview_active())
                    || (self.document().kind() == DocumentKind::Tex
                        && self.synctex.artifact.is_some())
            }
        }
    }

    pub(crate) fn take_window_request(&mut self) -> Option<EditorWindowRequest> {
        self.pending_window_requests.pop_front()
    }

    pub(crate) fn can_reuse_for_external_open(&self) -> bool {
        self.document().path().is_none() && !self.is_dirty() && !self.document_flow_busy()
    }

    pub(crate) fn open_external_path(&mut self, path: PathBuf) {
        self.queued_open_requests.push_back(path);
    }

    pub(crate) fn window_title(&self) -> String {
        self.title()
    }

    pub(crate) fn active_tab_for_window_restore(&self) -> Option<u64> {
        self.tabs.active_id()
    }

    pub(crate) fn window_layout(
        &self,
        active: Option<u64>,
    ) -> Option<crate::windowing::session_restore::WindowLayout> {
        let workspace = self.workspace_root.clone();
        if !workspace.is_dir()
            || workspace.to_str().is_none()
            || overleaf::reopen::temporary_root(&workspace).is_some()
        {
            return None;
        }
        let saved_path = |id| {
            let path = self.document_for_tab(id)?.path().as_ref()?;
            (path.to_str().is_some()
                && path.is_file()
                && overleaf::reopen::temporary_root(path).is_none())
            .then(|| path.clone())
        };
        Some(crate::windowing::session_restore::WindowLayout {
            workspace,
            documents: self.tabs.ids().filter_map(saved_path).collect(),
            active_file: active.and_then(saved_path),
            preview_file: self
                .tabs
                .preview_id()
                .filter(|_| self.tabs.uses_designated_preview())
                .and_then(saved_path),
            theme: self.window_theme.clone(),
        })
    }

    pub(crate) fn restore_window_layout(
        &mut self,
        layout: crate::windowing::session_restore::WindowLayout,
        context: &egui::Context,
    ) {
        self.window_theme = layout.theme;
        // Managed workspaces restore their own ordered root-bound pages after
        // the authoritative project session has been reopened.
        if self.restores_managed_workspace() {
            return;
        }
        for path in layout.documents {
            if path.is_absolute() && path.is_file() {
                self.open_tab_path(path, context);
            }
        }
        if let Some(id) = layout
            .preview_file
            .and_then(|path| self.source_tab_for_path(&path))
        {
            self.select_preview_tab(id, context);
        }
        if let Some(id) = layout
            .active_file
            .and_then(|path| self.source_tab_for_path(&path))
        {
            self.activate_tab(id, context);
        }
    }

    pub(crate) fn document_key(&self) -> DocumentKey {
        self.process_close.unwrap_or_else(|| self.document().key())
    }
    pub(crate) fn begin_process_close(&mut self) -> bool {
        if self.document_flow_busy() {
            return false;
        }
        if self.process_close.is_some() {
            return false;
        }
        self.process_close = Some(self.document().key());
        self.document_workflow.revoke_close();
        self.request_document_replacement(
            DeferredDocumentAction::CloseWindow,
            "closing all document windows",
        );
        true
    }
    pub(crate) fn process_close_answer(&self) -> Option<bool> {
        if !self.process_close_pending() {
            return None;
        }
        if self.close_accepted() {
            Some(true)
        } else if !self.document_flow_busy() {
            Some(false)
        } else {
            None
        }
    }
    pub(crate) fn finish_process_close(&mut self, accepted: bool) {
        if self.process_close.take().is_none() {
            return;
        }
        if !accepted {
            self.tabs.approved.clear();
            self.document_workflow.revoke_close();
        }
    }
    pub(crate) fn process_close_pending(&self) -> bool {
        self.process_close.is_some()
    }

    pub(crate) fn is_dirty_for_close(&self) -> bool {
        self.is_dirty()
            || self.tabs.ids().any(|id| {
                self.tabs.active_id() != Some(id)
                    && self
                        .document_for_tab(id)
                        .is_some_and(DocumentSession::is_dirty)
            })
    }

    pub(crate) fn close_accepted(&self) -> bool {
        self.document_workflow.may_close(self.document().key()) && self.tabs_close_approved()
    }

    pub(crate) fn finish_window_close(&mut self) {
        if !self.lifecycle.suspend() {
            return;
        }
        self.background_activity = BackgroundActivity::default();
        self.reset_parked_panes();
        self.tex_parked_document = None;
        self.tex_service.begin_shutdown();
        self.overleaf = overleaf::State::default();
        self.window_theme_scope = None;
        self.diagnostic_fix = diagnostic_fix::State::default();
        self.tex_refactor = tex_refactor::State::default();
        self.autofix = autofix::State::default();
        self.workspace_switch = workspace_switch::State::default();
        self.terminal = TerminalTabs::default();
        self.bottom_panel = BottomPanel::default();
        self.tabs = self.tabs.empty_after();
        self.clear_source_document_caches();
        self.queue_history_restore();
        let _ = self.compiler.pause(self.document().revision());
        self.stop_tinymist_session();
        self.suspend_ltex_checks();
        self.preview.suspend_document("No document window is open");
        self.discard_webview();
        self.clear_pdf_views();
        self.compile_deadline = None;
        self.project_index_deadline.clear();
        self.project_index_job.supersede();
        self.workspace_service.unsubscribe();
        self.workspace = None;
        self.explorer.clear_workspace_filter();
        self.workspace_error = None;
        self.project_index = ProjectIndex::default();
        // Read results are discarded. Exclusive mutations detach to the
        // process completion mailbox instead of being canceled on close.
        self.git = Default::default();
        self.git_editor = Default::default();
        self.local_save = Default::default();
        if let Some(operation) = self.document_workflow.current_save() {
            self.document_workflow.end_save(operation.id);
        }
        self.asset_thumbnail_token.advance();
        self.asset_thumbnail_loader
            .cancel_before(self.asset_thumbnail_token);
        self.close_app_popup();
        self.diagnostic_tooltip = None;
        self.tooltip_request = None;
        self.document_workflow.revoke_close();
    }

    pub(crate) fn observe_background_activity(
        &mut self,
        context: &egui::Context,
        owner: egui::ViewportId,
        focus: crate::window_host::InputFocus,
        now: Instant,
    ) -> Option<Duration> {
        if !self.lifecycle.allows_document_work() || self.snapshot_scene.is_some() {
            return None;
        }
        let focused = match focus {
            crate::window_host::InputFocus::Unknown => None,
            crate::window_host::InputFocus::Unfocused => Some(false),
            crate::window_host::InputFocus::Focused(viewport) => {
                Some(owned_input_viewports(owner).contains(&viewport))
            }
        };
        let was_parked = self.background_activity.is_parked();
        let deadline = self.background_activity.observe(
            focused,
            now,
            self.settings.background_parking_timeout(),
        );
        if was_parked && !self.background_activity.is_parked() {
            self.reset_parked_panes();
            context.request_repaint_of(owner);
        }
        if self.background_activity.is_parked() {
            if !was_parked {
                self.terminal.release_hidden_presentation_caches();
            }
            self.park_tex_language_services();
            self.park_ltex_language_service();
            self.park_writing_checker();
            self.release_hidden_pdfium_rasters();
        }
        #[cfg(target_os = "macos")]
        self.webview_snapshot
            .set_parked(self.background_activity.is_parked());
        deadline
    }

    fn clear_source_document_caches(&mut self) {
        self.editor_data = EditorDerivedData::default();
        self.source_rows = Default::default();
        self.guide_levels = Default::default();
        self.highlighter.clear_source_cache();
        self.generic_highlighter.clear_source_cache();
    }

    pub(crate) fn request_window_resume(&mut self) {
        self.lifecycle.request_resume();
    }

    pub(crate) fn reuse_dormant_window(&mut self, request: EditorWindowRequest) {
        self.window_theme = None;
        self.lifecycle.request_resume();
        match request {
            EditorWindowRequest::New { workspace_root } => {
                self.workspace_root = canonical_or_absolute(&workspace_root);
                self.remember_workspace(&self.workspace_root.clone());
                self.tabs = self.tabs.empty_after();
            }
            EditorWindowRequest::Open(path) if path.is_dir() => {
                self.workspace_root = canonical_or_absolute(&path);
                self.remember_workspace(&self.workspace_root.clone());
                self.tabs = self.tabs.empty_after();
            }
            EditorWindowRequest::Open(path) => self.open_external_path(path),
        }
    }

    pub(crate) fn needs_visible_window(&self) -> bool {
        self.lifecycle.needs_visible_window()
    }

    /// No painting or stale root input in eframe's hidden-window logic hook.
    pub(crate) fn hidden_host_logic(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let _span = crate::performance::span("host.dormant.logic");
        self.restore_preview_window(context);
        ChildViewHost::dormant_owner(context);
        self.poll_demo_file(context);
        self.process_open_requests(context);
        self.execute_pending_document_action(context, frame);
        self.poll_export_dialog(context);
        self.poll_pdf_print(context, frame);
        self.poll_tool_picker(context);
        self.poll_document_dialog(context);
        self.poll_file_import(context);
        self.poll_package_catalog(context);
        self.poll_font_catalog(context);
        self.consume_settings_actions(context, frame);
        let was_visible = self.settings_visible;
        self.process_native_menu_commands(context, frame);
        if self.window_host.is_root()
            && let Some(destination) = self.take_settings_open_request()
        {
            self.open_global_settings(context, destination);
        }
        if was_visible != self.settings_visible {
            let child = scoped_child_viewport_id(context, "tiptoptyp-settings");
            context
                .send_viewport_cmd_to(child, egui::ViewportCommand::Visible(self.settings_visible));
            if self.settings_visible {
                context.send_viewport_cmd_to(child, egui::ViewportCommand::Minimized(false));
                crate::window_host::focus(
                    context,
                    child,
                    crate::window_host::FocusCause::UserAction,
                );
            }
        }
        // Drain canceled service results without accepting them or retrying.
        while self.compiler.try_recv().is_some() {}
        while self.asset_loader.try_recv().is_some() {}
        while self.asset_thumbnail_loader.try_recv().is_some() {}
        while self.tinymist.try_recv().is_some() {}
        self.tick_history_restore(context);
        self.record_notice_transition();
    }

    pub(crate) fn hidden_host_ui(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let _span = crate::performance::span("host.dormant.ui");
        if let Some(appearance) = theme::window_appearance_for(context, context.viewport_id()) {
            theme::activate_window_appearance(context, &appearance);
        }
        self.sync_runtime_settings(context);
        self.apply_child_actions(context);
        if owner_has_focused_viewport(context, context.viewport_id(), false) {
            self.handle_shortcuts(context, frame);
        }
        self.show_settings_window(context, frame);
        self.show_snippet_editor_window(context);
        self.show_shortcut_editor_window(context);
        self.show_typst_overrides_window(context);
        self.show_workspace_chooser(context);
        self.show_package_manager_window(context);
        self.show_window_theme(context);
        self.show_app_modal_window(context);
    }

    pub(crate) fn register_dormant_settings(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        // Once allocated as a process host, keep this native surface alive
        // across document resumes. Dropping it can detach the current CGL
        // view before eframe switches back to the root surface.
        self.retain_settings_viewport = true;
        self.show_settings_window(context, frame);
    }

    pub(crate) fn show_window_notice(&mut self, message: String) {
        self.report_action(NoticeKind::Info, message);
    }

    fn is_dirty(&self) -> bool {
        self.document().is_dirty()
    }

    fn document_name(&self) -> String {
        self.document().name()
    }

    fn title(&self) -> String {
        if self.tabs.is_empty() {
            return format!(
                "{} — tiptoptyp",
                self.workspace_root
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
            );
        }
        let dirty = if self.is_dirty() { "*" } else { "" };
        format!("{}{dirty} — tiptoptyp", self.document_name())
    }

    fn update_title(&mut self, context: &egui::Context) {
        let title = self.title();
        if title != self.last_title {
            context.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    fn current_directory(&self) -> Option<PathBuf> {
        self.document()
            .path()
            .as_ref()
            .and_then(|path| path.parent())
            .map(Path::to_path_buf)
            .or_else(|| {
                self.workspace_root
                    .is_dir()
                    .then(|| self.workspace_root.clone())
            })
            .or_else(|| std::env::current_dir().ok())
    }

    fn project_root(&self) -> PathBuf {
        self.workspace_root.clone()
    }

    fn request_font_catalog_scan(&mut self, context: &egui::Context) {
        let root = self.project_root();
        self.font_catalog_root = root.clone();
        if let Err(error) =
            self.font_catalog_scan
                .start_and_repaint("tiptoptyp-font-catalog", context, move || {
                    Ok((root.clone(), FontCatalog::discover(&root)))
                })
        {
            self.notice = Some(Notice {
                message: format!("Could not start font discovery: {error}"),
                kind: NoticeKind::Error,
            });
        }
    }

    fn poll_font_catalog(&mut self, context: &egui::Context) {
        if self.snapshot_scene.is_some() {
            self.font_catalog_scan.supersede();
            return;
        }
        if self.font_catalog_root != self.project_root() {
            self.request_font_catalog_scan(context);
        }
        let (root, catalog) = match self.font_catalog_scan.poll() {
            LatestJobPoll::Idle => return,
            LatestJobPoll::Pending => {
                context.request_repaint_after(Duration::from_millis(100));
                return;
            }
            LatestJobPoll::Ready(result) => result,
            LatestJobPoll::Failed(error) => {
                self.notice = Some(Notice {
                    message: format!("Font discovery stopped unexpectedly: {error}"),
                    kind: NoticeKind::Error,
                });
                return;
            }
        };
        if root != self.project_root() {
            return;
        }
        let font_files_changed = !self
            .font_catalog
            .workspace_files_match(catalog.workspace_files());
        self.font_catalog = catalog;
        self.font_catalog_revision = self.font_catalog_revision.wrapping_add(1);
        if font_files_changed {
            self.restart_tinymist();
            self.schedule_compile_now();
        }
    }

    fn open_package_manager(&mut self, context: &egui::Context) {
        self.packages_visible = true;
        self.close_app_popup();
        if self.package_catalog.is_none() && !self.package_catalog_job.is_running() {
            self.request_package_catalog(context);
        }
    }

    fn request_package_catalog(&mut self, context: &egui::Context) {
        let roots = PackageRoots::standard();
        if self.package_catalog.is_none() {
            self.package_catalog = Some(PackageCatalogLoad::load_installed(&roots));
        }
        if let Err(error) = self.package_catalog_job.start_and_repaint(
            "tiptoptyp-package-catalog",
            context,
            move || Ok(PackageCatalogLoad::load(&roots)),
        ) {
            self.notice = Some(Notice {
                message: format!("Could not start package discovery: {error}"),
                kind: NoticeKind::Error,
            });
        }
    }

    fn poll_package_catalog(&mut self, context: &egui::Context) {
        match self.package_uninstall.poll() {
            LatestJobPoll::Ready(message) => {
                self.notice = Some(Notice {
                    message,
                    kind: NoticeKind::Success,
                });
                self.package_catalog = None;
                self.request_package_catalog(context);
            }
            LatestJobPoll::Failed(error) => {
                self.show_file_error(error);
                self.package_catalog = None;
                self.request_package_catalog(context);
            }
            LatestJobPoll::Pending | LatestJobPoll::Idle => {}
        }
        let viewport = scoped_child_viewport_id(context, "tiptoptyp-packages");
        match self.package_catalog_job.poll() {
            LatestJobPoll::Ready(catalog) => {
                self.package_catalog = Some(catalog);
                context.request_repaint_of(viewport);
            }
            LatestJobPoll::Failed(error) => {
                context.request_repaint_of(viewport);
                self.notice = Some(Notice {
                    message: format!("Package discovery stopped: {error}"),
                    kind: NoticeKind::Error,
                });
            }
            LatestJobPoll::Pending | LatestJobPoll::Idle => {}
        }
    }

    fn selected_font_family(
        &self,
        path: Option<&str>,
        family: Option<&str>,
    ) -> Option<&FontFamily> {
        self.font_catalog.selected_family(Path::new(path?), family)
    }

    fn designated_preview_path(&self) -> Option<PathBuf> {
        // A QA scene previews its explicit fixture, regardless of the user's
        // saved project entry. Do not mutate the persisted setting.
        if self.snapshot_scene.is_some_and(|scene| {
            !matches!(
                scene,
                UiSnapshotScene::Tabs | UiSnapshotScene::TabsPdf | UiSnapshotScene::TabsImage
            )
        }) {
            return None;
        }
        if self.tabs.uses_designated_preview() {
            return self
                .tab_preview_document()
                .filter(|document| {
                    LanguageSupport::for_document(document.kind())
                        .build
                        .is_some()
                })
                .map(|document| {
                    document.path().clone().unwrap_or_else(|| {
                        self.untitled_tab_path(
                            self.tabs.preview_id().expect("preview tab must exist"),
                        )
                    })
                });
        }
        None
    }

    fn preview_document_path(&self) -> PathBuf {
        self.designated_preview_path()
            .or_else(|| {
                (LanguageSupport::for_document(self.document().kind())
                    .build
                    .is_some())
                .then(|| self.document().path().clone())
                .flatten()
            })
            .unwrap_or_else(|| {
                self.project_root()
                    .join(".tiptoptyp")
                    .join("documents")
                    .join(format!(
                        "untitled.{}",
                        self.preview_document_kind()
                            .typesetting_language()
                            .map_or("txt", |language| language.extension())
                    ))
            })
    }

    fn source_preview_available(&self) -> bool {
        !self.tabs.is_empty()
            && source_preview_available_for(
                self.document().kind(),
                self.designated_preview_path().is_some(),
            )
    }

    fn current_is_preview_document(&self) -> bool {
        if self.tabs.uses_designated_preview() {
            return self.tabs.active_id() == self.tabs.preview_id()
                && LanguageSupport::for_document(self.document().kind())
                    .build
                    .is_some();
        }
        match &self.document().path() {
            Some(path) => same_path(path, &self.preview_document_path()),
            None => {
                self.designated_preview_path().is_none()
                    && LanguageSupport::for_document(self.document().kind())
                        .build
                        .is_some()
            }
        }
    }

    fn preview_document_source(&self) -> Result<Arc<str>, String> {
        let capture = |document: &DocumentSession| {
            if document.config().is_none() {
                return Ok(document.snapshot().shared_source());
            }
            document
                .canonical_snapshot()
                .map(|snapshot| Arc::from(snapshot.source()))
                .map_err(|error| error.to_string())
        };
        if self.tabs.uses_designated_preview()
            && let Some(document) = self.tab_preview_document().filter(|document| {
                LanguageSupport::for_document(document.kind())
                    .build
                    .is_some()
            })
        {
            return capture(document);
        }
        let path = self.preview_document_path();
        if self.current_is_preview_document() {
            return capture(self.document());
        }
        fs::read_to_string(&path)
            .map(Arc::from)
            .map_err(|error| format!("Could not read preview entry {}: {error}", path.display()))
    }

    fn canonical_document_source(&self) -> Result<String, String> {
        if self.document().config().is_none() {
            return Ok(self.document().source().clone());
        }
        self.document()
            .canonical_snapshot()
            .map(|snapshot| snapshot.source().to_owned())
            .map_err(|error| error.to_string())
    }

    fn schedule_project_index(&mut self) {
        if !self.lifecycle.allows_document_work() || self.tabs.is_empty() {
            return;
        }
        self.project_index_deadline
            .schedule(Instant::now() + PROJECT_INDEX_DEBOUNCE);
    }

    fn rebuild_project_index(&mut self, context: &egui::Context) {
        self.project_index_deadline.clear();
        let main = self.preview_document_path();
        let root = self.tab_preview_root().to_owned();
        let mut overrides = BTreeMap::new();
        if let Err(()) = self.collect_tab_sources(&mut overrides) {
            self.project_index_job.supersede();
            return;
        }
        if let Err(error) = self.project_index_job.request(
            ProjectIndexInput {
                source_directory: self.preview_source_directory(),
                root,
                main,
                overrides,
            },
            crate::worker::RepaintTarget::current(context),
        ) {
            self.notice = Some(Notice {
                message: {
                    self.activity.index_error = Some(error.clone());
                    format!("Could not start project index: {error}")
                },
                kind: NoticeKind::Error,
            });
        }
    }

    fn tick_project_index(&mut self, context: &egui::Context) {
        match self.project_index_job.poll() {
            ProjectIndexPoll::Ready(index) if !self.project_index_deadline.is_pending() => {
                self.activity.index_error = None;
                self.project_index = *index;
                self.invalidate_parked_panes();
            }
            ProjectIndexPoll::Failed(error) => {
                self.activity.index_error = Some(error.clone());
                self.notice = Some(Notice {
                    message: format!("Project index stopped: {error}"),
                    kind: NoticeKind::Error,
                });
            }
            ProjectIndexPoll::Idle | ProjectIndexPoll::Pending | ProjectIndexPoll::Ready(_) => {}
        }
        let Some(remaining) = self.project_index_deadline.remaining(Instant::now()) else {
            return;
        };
        if remaining.is_zero() {
            self.rebuild_project_index(context);
        } else {
            context.request_repaint_after(remaining);
        }
    }

    fn toggle_file_for_preview(&mut self, path: PathBuf, context: &egui::Context) {
        let root = canonical_or_absolute(&self.workspace_root);
        let path = canonical_or_absolute(&path);
        if !path.starts_with(&root) || !path.is_file() || !LanguageSupport::path_can_build(&path) {
            self.notice = Some(Notice {
                message:
                    "Choose a Typst, LaTeX or Markdown file inside the current project for preview"
                        .to_owned(),
                kind: NoticeKind::Error,
            });
            return;
        }
        if self.document_flow_busy() {
            return;
        }
        let active = self.tabs.active_id();
        if self.open_tab_path(path, context) {
            let preview = self.tabs.active_id().expect("opened tab must be active");
            self.select_preview_tab(preview, context);
            if let Some(active) = active {
                self.activate_tab(active, context);
            }
        }
    }

    fn remember_open_document(&mut self, path: &Path) {
        if self.is_overleaf_path(path) {
            return;
        }
        let Some(parent) = path.parent() else {
            return;
        };
        let root = if path.starts_with(&self.workspace_root) {
            self.workspace_root.clone()
        } else {
            canonical_or_absolute(&discover_project_root(parent))
        };
        let path = canonical_or_absolute(path);
        let (Some(key), Some(value)) = (root.to_str(), path.to_str()) else {
            return;
        };
        self.remember_workspace(&root);
        self.record_workspace_document(key.to_owned(), value);
        self.track_folders();
    }

    fn record_workspace_document(&mut self, key: String, value: &str) {
        let value = value.to_owned();
        self.settings
            .last_opened_files
            .insert(key.clone(), value.clone());
        if let Some(pending) = &mut self.pending_settings {
            pending.last_opened_files.insert(key.clone(), value.clone());
        }
        trim_file_history(&mut self.settings.last_opened_files, &key);
        if let Some(pending) = &mut self.pending_settings {
            trim_file_history(&mut pending.last_opened_files, &key);
        }
    }

    fn mark_edited(&mut self) {
        if self.document_mut().take_edit().is_none() {
            return;
        }
        self.stop_overleaf_cursor();
        self.autofix.cancel_tab(self.tabs.active_id());
        self.activity.completion = None;
        self.activity.hover = None;
        self.activity.intelligence_error = None;
        self.queue_preview_follow();
        self.formatting.cancel();
        self.tooltip_request = None;
        self.notice = None;
        self.clear_editor_hover();
        self.editor_completion = None;
        if LanguageSupport::for_document(self.document().kind())
            .build
            .is_some()
        {
            self.pdf_output_record_mut().pdf_output.invalidate();
            let tex_overlay = self.tex_edit_affects_preview();
            let debounce = if tex_overlay && matches!(self.preview.status, PreviewStatus::Ready(_))
            {
                // An edit after a completed TeX preview can start in this frame.
                // Subsequent edits during the build still coalesce.
                Duration::ZERO
            } else {
                COMPILE_DEBOUNCE
            };
            if tex_overlay {
                // Supersede an in-flight build immediately, before debounce:
                // its preview revision can be unchanged when another TeX tab
                // supplied the edited root or included-file overlay.
                self.invalidate_tex_build_inputs();
            }
            // TeX builds see dirty open buffers. Typst CLI builds retain their
            // existing saved-dependency policy; Tinymist synchronizes all tabs.
            self.compile_deadline = ((self.current_is_preview_document() || tex_overlay)
                && self.preview_processing_enabled()
                && self.may_run_compilation())
            .then(|| Instant::now() + debounce);
            if self.compile_deadline.is_some() {
                self.preview.status = PreviewStatus::Waiting;
            }
        } else {
            self.compile_deadline = None;
        }
        if LanguageSupport::for_document(self.document().kind()).language_service
            == Some(LanguageServiceKind::Tinymist)
            && !self.history_run.deferring(self.document().key())
        {
            // Pausing freezes preview output, not the language server. Keep the
            // exact document version synchronized so completions, hover,
            // formatting, and diagnostics continue to describe this buffer.
            if let Err(error) = self.sync_tinymist_change() {
                self.preview.tinymist_state = ServiceState::Degraded(error);
            }
        }
        if self.document().kind().is_typst_or_tex()
            || (self.is_bibliography() && self.preview_document_kind() == DocumentKind::Tex)
        {
            self.schedule_project_index();
        }
        self.schedule_autosave_if_needed();
    }

    fn schedule_autosave_if_needed(&mut self) {
        let deadline = (self.snapshot_scene.is_none()
            && self.settings.auto_save
            && self.document().path().is_some()
            && self.document().is_dirty())
        .then(|| Instant::now() + Duration::from_millis(self.settings.auto_save_delay_ms.max(100)));
        self.set_active_autosave_deadline(deadline);
    }

    fn tick_autosave(&mut self, context: &egui::Context) {
        if self.local_save.is_running() || self.document_workflow.save_in_flight() {
            return;
        }
        if self.snapshot_scene.is_some() {
            self.set_active_autosave_deadline(None);
            return;
        }
        if self.document_workflow.has_dialog() || self.document_workflow.modal().is_some() {
            return;
        }
        let Some(deadline) = self.active_autosave_deadline() else {
            return;
        };
        if !self.settings.auto_save || !self.is_dirty() {
            self.set_active_autosave_deadline(None);
            return;
        }
        let now = Instant::now();
        if deadline > now {
            context.request_repaint_after(deadline - now);
            return;
        }
        self.set_active_autosave_deadline(None);
        let Some(path) = self.document().path().clone() else {
            return;
        };

        self.save_to_with_intent(path, SaveIntent::Auto, context);
    }

    fn editor_revision(&self) -> DocumentKey {
        self.document().key()
    }

    fn prepare_editor_source_data(&mut self) {
        self.editor_data.set_document_kind(self.document().kind());
        let projected = self.document().config().is_some();
        self.editor_data.set_mitex_dollars(projected);
        self.highlighter.set_mitex_dollars(projected);
        self.editor_data.prepare_source(&self.document().snapshot());
    }

    fn prepare_editor_data(&mut self) {
        self.prepare_diagnostic_visibility(None);
        self.prepare_editor_source_data();
        let document = self.editor_revision();
        let current_path = self.document().path().clone();
        let virtual_path = self.tinymist_document_path();
        let current_is_preview = self.current_is_preview_document();
        self.editor_data.prepare_diagnostics(
            document,
            self.diagnostic_regions.generation,
            current_path.as_deref(),
            &virtual_path,
            current_is_preview,
            &self.preview.diagnostics,
            &self.preview.editor_diagnostics,
            &self.diagnostic_regions.suppressed,
        );
    }

    fn mark_diagnostics_changed(&mut self) {
        self.preview.mark_diagnostics_changed();
    }

    fn update_image_residency(&mut self) {
        let is_image = self.document().kind() == DocumentKind::Image;
        let visible = self
            .asset_preview
            .content
            .pages()
            .iter()
            .take(if is_image { usize::MAX } else { 0 })
            .filter_map(|page| page.resident.as_ref().map(|resident| resident.lease.id()));
        crate::image_residency::set_owner_visible(self.document().key().owner, visible);
        if self.document().kind() == DocumentKind::Image
            && !self.asset_preview.has_resident_pages()
            && matches!(self.asset_preview.status, PreviewStatus::Ready(_))
            && let Some(path) = self.document().path().clone()
        {
            self.request_asset(path);
        }
    }

    fn receive_asset_results(&mut self, context: &egui::Context) {
        while let Some(result) = self.asset_loader.try_recv() {
            self.accept_asset_result(context, result);
        }
    }

    fn accept_asset_result(&mut self, context: &egui::Context, result: crate::asset::AssetResult) {
        if result.token != self.asset_token || !self.document().kind().preview_only() {
            return;
        }
        match result.output {
            Ok(LoadedAsset::Image(page)) => {
                let key = ArtifactKey::unversioned(self.document().revision());
                let image_size = page.size;
                let mut texture =
                    make_preview_texture(context, self.document().key().owner, key, 0, page, false);
                // Native PDF pages are 144-DPI rasters interpreted in
                // 72-point coordinates. Doubling the image's logical
                // raster size cancels that conversion and makes 100% mean
                // one source image pixel per UI point.
                texture.size = [
                    image_size[0].saturating_mul(2),
                    image_size[1].saturating_mul(2),
                ];
                self.asset_preview.replace_asset(key, None, vec![texture]);
            }
            Ok(LoadedAsset::Pdf { bytes }) => {
                let key = ArtifactKey::unversioned(self.document().revision());
                self.asset_preview
                    .replace_asset(key, Some(bytes.into()), Vec::new());
                if let Some(page) = self.pending_asset_page.take() {
                    self.pdfium_asset.go_to_page(page);
                }
                if !self.source_preview_available() {
                    self.complete_pending_export();
                }
            }
            Err(error) => self.fail_preview_asset_load(error),
        }
    }

    fn receive_asset_thumbnail_results(&mut self, context: &egui::Context) {
        while let Some(outcome) = self.asset_thumbnail_loader.try_recv() {
            let result = match outcome {
                Ok(result) => result,
                Err(error) => {
                    if let Some(hover) = &mut self.asset_hover {
                        hover.content = AssetHoverContent::Error(error);
                    }
                    continue;
                }
            };
            if !asset_thumbnail_result_matches(self.asset_hover.as_ref(), &result) {
                continue;
            }
            let content = match result.output {
                Ok(thumbnail) => {
                    let expected_bytes = thumbnail.size[0]
                        .checked_mul(thumbnail.size[1])
                        .and_then(|pixels| pixels.checked_mul(4));
                    if expected_bytes != Some(thumbnail.rgba.len()) {
                        AssetHoverContent::Error(
                            "The decoded asset thumbnail had invalid pixel data".to_owned(),
                        )
                    } else {
                        let image = ColorImage::from_rgba_unmultiplied(
                            thumbnail.size,
                            thumbnail.rgba.as_ref(),
                        );
                        let texture = context.load_texture(
                            format!("asset-hover-{}", result.token),
                            image,
                            TextureOptions::LINEAR,
                        );
                        AssetHoverContent::Ready {
                            texture,
                            source_size: thumbnail.size,
                        }
                    }
                }
                Err(error) => AssetHoverContent::Error(error),
            };
            if let Some(hover) = &mut self.asset_hover {
                hover.content = content;
            }
        }
    }

    fn update_asset_hover(&mut self, context: &egui::Context) {
        if self.snapshot_scene == Some(UiSnapshotScene::AssetPreview) {
            return;
        }
        let candidate = current_asset_hover_candidate(context);
        let Some(candidate) = candidate else {
            if !native_tooltip_handoff_active(context, false) {
                self.clear_asset_hover();
            }
            return;
        };
        if native_tooltip_handoff_blocks(context, candidate.origin) {
            return;
        }

        self.diagnostic_tooltip = None;
        self.clear_editor_hover();
        clear_native_hover_overlay(context);

        let target_changed = self
            .asset_hover
            .as_ref()
            .is_none_or(|hover| hover.path != candidate.path || hover.kind != candidate.kind);
        if target_changed {
            self.asset_thumbnail_token.advance();
            let token = self.asset_thumbnail_token;
            let request =
                self.asset_thumbnail_loader
                    .request(token, candidate.path.clone(), candidate.kind);
            self.asset_hover = Some(AssetHoverState {
                origin: candidate.origin,
                anchor: candidate.anchor,
                placement: candidate.placement,
                path: candidate.path,
                kind: candidate.kind,
                opacity: candidate.opacity,
                token,
                content: request
                    .map_or_else(AssetHoverContent::Error, |_| AssetHoverContent::Loading),
            });
        } else if let Some(hover) = &mut self.asset_hover {
            hover.origin = candidate.origin;
            hover.anchor = candidate.anchor;
            hover.placement = candidate.placement;
            hover.opacity = candidate.opacity;
        }
    }

    fn clear_asset_hover(&mut self) {
        if self.asset_hover.take().is_some() {
            self.asset_thumbnail_token.advance();
            self.asset_thumbnail_loader
                .cancel_before(self.asset_thumbnail_token);
        }
    }

    fn schedule_compile_now(&mut self) {
        let transition = self
            .preview
            .transition(PreviewTransitionEvent::RenderRequested);
        self.apply_preview_transition(transition, None);
    }

    fn schedule_compile_now_io(&mut self) {
        if !self.lifecycle.allows_document_work()
            || !self.preview_processing_enabled()
            || !self.may_run_compilation()
        {
            self.compile_deadline = None;
            return;
        }
        self.compile_deadline = Some(Instant::now());
        self.preview.status = PreviewStatus::Waiting;
    }

    fn may_run_compilation(&self) -> bool {
        !self.restoring_overleaf_pages()
            && compilation_run_allowed(
                self.compilation_paused
                    || (self.preview_document_kind() == DocumentKind::Tex
                        && !self.settings.tex.build_enabled),
                (self.document_workflow.pending_export.is_some() || self.print_build_pending())
                    && (self.preview_document_kind() != DocumentKind::Tex
                        || self.settings.tex.build_enabled),
                self.captures.has_pending_for("main"),
            )
    }

    fn toggle_compilation_paused(&mut self) {
        self.compilation_paused = !self.compilation_paused;
        if self.compilation_paused {
            if !self.may_run_compilation() {
                self.compile_deadline = None;
                self.activity.build = crate::activity::Activity::Inactive("Paused");
                if let Err(error) = self.compiler.pause(self.document().revision()) {
                    self.activity.build = crate::activity::Activity::Failed(error.clone());
                    self.compilation_paused = false;
                    self.notice = Some(Notice {
                        message: format!("Could not pause the Typst watcher: {error}"),
                        kind: NoticeKind::Error,
                    });
                    return;
                }
            }
            let transition = self
                .preview
                .transition(PreviewTransitionEvent::PauseChanged {
                    generation: self.tinymist_sync.generation(),
                    paused: true,
                });
            self.apply_preview_transition(transition, None);
            let (message, kind) = compilation_notice(true);
            self.report_action(kind, message);
        } else {
            let transition = self
                .preview
                .transition(PreviewTransitionEvent::PauseChanged {
                    generation: self.tinymist_sync.generation(),
                    paused: false,
                });
            self.apply_preview_transition(transition, None);
            let transition = self
                .preview
                .transition(PreviewTransitionEvent::RenderRequested);
            self.apply_preview_transition(transition, None);
            let (message, kind) = compilation_notice(false);
            self.report_action(kind, message);
        }
    }

    fn compile_pdf(&mut self, frame: Option<&eframe::Frame>) {
        if !self.source_preview_available() {
            self.notice = Some(Notice {
                message: "Compile needs a typesetting preview entry".to_owned(),
                kind: NoticeKind::Info,
            });
            return;
        }
        let designated = self.designated_preview_path();
        let destination = if self.tabs.uses_designated_preview() {
            self.tab_preview_document().and_then(|document| {
                default_compile_pdf_path(None, document.kind(), document.path().as_deref())
            })
        } else {
            default_compile_pdf_path(
                designated.as_deref(),
                self.document().kind(),
                self.document().path().as_deref(),
            )
        };
        let destination = destination.map(|default| {
            self.current_tex_build()
                .map_or(default, |info| info.entry.with_extension("pdf"))
        });
        let Some(path) = destination else {
            // An unsaved Typst document has no meaningful adjacent output
            // path, so ask once where its first PDF should be written.
            self.choose_pdf_output(frame, PdfWriteIntent::Compile);
            return;
        };
        let admitted = self.document_workflow.pending_export.is_none();
        self.finish_pdf_output(path, PdfWriteIntent::Compile);
        if admitted && let Some(pending) = &mut self.document_workflow.pending_export {
            pending.automatic_destination = true;
        }
    }

    fn clear_preview_for_document(&mut self, preserve_designated_preview: bool) {
        self.snippet_session = None;
        self.activity.completion = None;
        self.activity.hover = None;
        self.activity.intelligence_error = None;
        self.activity.diagnostics = Default::default();
        self.activity.format_error = None;
        self.pdfium_asset = Default::default();
        if !preserve_designated_preview {
            self.activity.build = Default::default();
            self.pdfium_preview = Default::default();
            self.web_search_query.clear();
            self.web_search_offset = 0;
        }
        self.formatting.cancel();
        self.external_file_change_notice = None;
        self.external_file_stamp = self
            .document()
            .path()
            .as_deref()
            .and_then(|path| external_file_stamp(path).ok());
        self.asset_token.advance();
        self.asset_loader.cancel_before(self.asset_token);
        self.asset_preview
            .clear_for_document(self.document().revision(), false);
        let preview_revision = self.preview_document_revision();
        self.preview
            .clear_for_document(preview_revision, preserve_designated_preview);
        self.pending_asset_page = None;
        self.clear_editor_hover();
        self.clear_asset_hover();
        self.cancel_pdf_output_if_source_changed();
    }

    fn handle_shortcuts(&mut self, context: &egui::Context, frame: Option<&eframe::Frame>) {
        let shortcut_viewport = focused_input_viewport(context);
        if self.tool_dialog_open()
            || self.liquid.visible()
            || self.diagnostic_fix.visible()
            || self.tex_refactor.visible()
        {
            handle_window_management_shortcuts(
                context,
                shortcut_viewport,
                &self.settings.effective_shortcuts(),
            );
            return;
        }
        // Settings is a native keyboard owner. Its callback handles its own
        // controls and shortcuts; the document router must not read that input.
        if [
            "tiptoptyp-settings",
            "tiptoptyp-shortcuts",
            snippet_window::SALT,
            overleaf::SALT,
            workspace_creation::SALT,
        ]
        .into_iter()
        .any(|salt| shortcut_viewport == scoped_child_viewport_id(context, salt))
        {
            return;
        }
        if self.overleaf.review.is_some() {
            let shortcuts = self.settings.effective_shortcuts();
            if !self.handle_terminal_shortcuts(context, shortcut_viewport, &shortcuts, frame) {
                self.handle_overleaf_review_shortcuts(context, shortcut_viewport);
            }
            return;
        }
        if self.version_history.is_some() {
            let shortcuts = self.settings.effective_shortcuts();
            if !self.handle_terminal_shortcuts(context, shortcut_viewport, &shortcuts, frame) {
                self.handle_version_history_shortcuts(context, shortcut_viewport);
            }
            return;
        }
        if self.history_diff.is_some()
            && shortcut_viewport == context.viewport_id()
            && !egui::Popup::is_any_open(context)
            && context.input_mut(|input| {
                crate::shortcuts::consume_dialog_action(
                    input,
                    &self.settings.effective_shortcuts(),
                    |action| action == ShortcutAction::CancelDialog,
                )
                .is_some()
            })
        {
            self.close_history_diff(context);
            return;
        }
        if self.handle_shortcut_capture(context, shortcut_viewport, context.viewport_id()) {
            return;
        }
        let shortcuts = self.settings.effective_shortcuts();
        if self.handle_tex_quick_fix_shortcuts(context, shortcut_viewport, &shortcuts) {
            return;
        }
        if self.handle_palette_shortcuts(context, shortcut_viewport, &shortcuts) {
            return;
        }
        if matches!(self.app_popup, Some(AppPopup::StatusLog { .. }))
            && shortcut_viewport == scoped_child_viewport_id(context, "tiptoptyp-popup-overlay")
        {
            if context
                .input_mut_for(shortcut_viewport, |input| {
                    consume_shortcut_action(input, &shortcuts, |action| {
                        matches!(
                            action,
                            ShortcutAction::CloseTab | ShortcutAction::StatusHistory
                        )
                    })
                })
                .is_some()
            {
                self.close_app_popup();
                crate::window_host::return_focus(context);
            } else if shortcuts
                .egui(ShortcutAction::CaptureUi)
                .is_some_and(|chord| {
                    context.input_mut_for(shortcut_viewport, |input| input.consume_shortcut(&chord))
                })
            {
                self.captures.queue_for_viewport(shortcut_viewport);
            }
            return;
        }
        if self.handle_vim_panel_shortcuts(context, shortcut_viewport)
            || self.handle_terminal_shortcuts(context, shortcut_viewport, &shortcuts, frame)
        {
            return;
        }
        // Cmd/Ctrl+Shift+A selects cells in the table workbench, not source or
        // text. Do not normalize it to TextEdit's less-specific Cmd/Ctrl+A.
        if shortcut_viewport == scoped_child_viewport_id(context, "tiptoptyp-table-editor")
            && context.input_for(shortcut_viewport, |input| input.events.iter().any(|event| matches!(event,
                egui::Event::Key { key: egui::Key::A, pressed: true, modifiers, .. } if modifiers.command && modifiers.shift
            )))
        { return; }
        context.input_mut_for(shortcut_viewport, |input| {
            find_bar::recover_shortcut_events(input, &shortcuts);
        });
        self.handle_extra_shortcuts(context, shortcut_viewport, &shortcuts);
        // egui allows extra Shift/Alt modifiers on a simpler shortcut. Consume
        // Cmd+Shift+W before the File menu's Cmd+W tab action.
        let child_focused = shortcut_viewport != context.viewport_id();
        if context.input_mut_for(shortcut_viewport, |input| {
            tabs::consume_window_close(input, &shortcuts, child_focused)
        }) {
            if self.table_editor.is_some()
                && shortcut_viewport == scoped_child_viewport_id(context, "tiptoptyp-table-editor")
            {
                self.cancel_table_editor(context);
                return;
            }
            context.send_viewport_cmd_to(shortcut_viewport, egui::ViewportCommand::Close);
        }
        if shortcut_viewport == context.viewport_id()
            && !self.tabs.is_empty()
            && !self.document_flow_busy()
            && !self.process_close_pending()
            && let Some(action) = context.input_mut(|input| {
                consume_shortcut_action(input, &shortcuts, |action| {
                    matches!(
                        action,
                        ShortcutAction::NextTab | ShortcutAction::PreviousTab
                    )
                })
            })
        {
            let count = self.tabs.len();
            let active = self.tabs.active_index().expect("non-empty tab set");
            let next_index = if action == ShortcutAction::PreviousTab {
                (active + count - 1) % count
            } else {
                (active + 1) % count
            };
            let next = self.tabs.id_at(next_index).unwrap();
            self.switch_to_tab(next, context);
        }
        if shortcut_viewport == context.viewport_id()
            || (shortcut_viewport == scoped_child_viewport_id(context, "tiptoptyp-popup-overlay")
                && matches!(self.app_popup, Some(AppPopup::GitChunk { .. })))
        {
            self.handle_hunk_shortcuts(context, shortcut_viewport, &shortcuts);
        }
        // Age the request on the owning document viewport's frame clock. The
        // target may be a child viewport that closes before clipboard delivery;
        // consulting a removed child's clock would panic in debug builds and
        // would not provide a bounded lifetime if that child stops rendering.
        let owner_frame = context.cumulative_frame_nr();
        let allow_requested_paste = self
            .pending_widget_paste
            .is_some_and(|pending| pending.admits(shortcut_viewport, owner_frame));
        let child_widget_focused = is_child_widget_viewport(context, shortcut_viewport);
        let requested_paste_admitted = !child_widget_focused
            && context.input_mut_for(shortcut_viewport, |input| {
                normalize_text_edit_shortcut_events(input, &shortcuts, allow_requested_paste)
            });
        let pending_paste_expired = self
            .pending_widget_paste
            .is_some_and(|pending| pending.expired(owner_frame));
        if requested_paste_admitted || pending_paste_expired {
            self.pending_widget_paste = None;
        }
        let editor_id = source_editor_id(context);
        let source_focused = shortcut_viewport == context.viewport_id()
            && context.memory(|memory| memory.focused()) == Some(editor_id);
        self.handle_vim_input(context, frame, source_focused);
        if self.snippet_session.is_some()
            && context.memory(|memory| memory.has_focus(editor_id))
            && focused_input_viewport(context) == context.viewport_id()
        {
            if context.input_mut(|input| input.consume_key(Modifiers::NONE, egui::Key::Escape)) {
                self.snippet_session = None;
            } else {
                let backwards = context.input(|input| input.modifiers.shift);
                let modifiers = if backwards {
                    Modifiers::SHIFT
                } else {
                    Modifiers::NONE
                };
                if context.input_mut(|input| input.consume_key(modifiers, egui::Key::Tab)) {
                    let session = self.snippet_session.as_mut().unwrap();
                    if let Some(range) = session.advance(backwards) {
                        self.pending_editor_selection = Some(EditorSelection::Focus(range));
                    }
                    if session.finished() {
                        self.snippet_session = None;
                    }
                }
            }
        }
        self.handle_editor_completion_keys(context);
        let completion_requested = source_focused
            && shortcuts
                .egui(ShortcutAction::Complete)
                .is_some_and(|shortcut| {
                    context
                        .input_mut_for(shortcut_viewport, |input| input.consume_shortcut(&shortcut))
                });
        if completion_requested {
            self.request_completions_at_caret(context);
        }
        let other_text_input_focused = shortcut_viewport
            == scoped_child_viewport_id(context, find_bar::VIEWPORT_SALT)
            || shortcut_viewport == scoped_child_viewport_id(context, preview_controls::SALT)
            || shortcut_viewport
                == crate::child_view::child_viewport_id(
                    scoped_child_viewport_id(context, "preview-window"),
                    preview_controls::SALT,
                )
            || (self.table_editor.is_some()
                && shortcut_viewport
                    == scoped_child_viewport_id(context, "tiptoptyp-table-editor"))
            || self.problems_focused(context, shortcut_viewport)
            || self.activity_focused(context, shortcut_viewport)
            || (!source_focused && context.egui_wants_keyboard_input());
        let can_sync_preview = (self.document().kind().is_typst()
            && self.interactive_preview_active())
            || (self.document().kind() == DocumentKind::Tex && self.synctex.artifact.is_some());
        let find_viewport = scoped_child_viewport_id(context, find_bar::VIEWPORT_SALT);
        let global_command = context.input_mut_for(shortcut_viewport, |input| {
            consume_shortcut(input, &shortcuts, |command| {
                matches!(
                    command_spec(command).menu,
                    CommandMenu::Application
                        | CommandMenu::File
                        | CommandMenu::View
                        | CommandMenu::Help
                ) || (shortcut_viewport != find_viewport
                    && matches!(command, AppCommand::Find | AppCommand::FindReplace))
                    || (can_sync_preview && command == AppCommand::SyncPreview)
                    || (!other_text_input_focused
                        && matches!(
                            command,
                            AppCommand::Format
                                | AppCommand::Autofix
                                | AppCommand::TexQuickFix
                                | AppCommand::FormatTexCodeBlock
                                | AppCommand::RedoAlternate
                                | AppCommand::ToggleComment
                                | AppCommand::NewTable
                                | AppCommand::EditTable
                                | AppCommand::LatexDiff
                        ))
            })
        });
        if let Some(command) = global_command {
            if command == AppCommand::CloseTab
                && shortcut_viewport == scoped_child_viewport_id(context, "preview-window")
            {
                self.restore_preview_window(context);
            } else {
                self.execute_app_command(command, context, frame);
            }
        }
        // Build actions share keys by default. Let the common dispatcher
        // choose the most specific binding before consuming an event.
        let build_action = context.input_mut_for(shortcut_viewport, |input| {
            consume_shortcut_action(input, &shortcuts, |action| {
                matches!(
                    action,
                    ShortcutAction::Compile | ShortcutAction::ToggleCompilation
                )
            })
        });
        match build_action {
            Some(ShortcutAction::Compile) => self.compile_pdf(frame),
            Some(ShortcutAction::ToggleCompilation)
                if compilation_pause_button_visible(
                    self.preview_language_support().build,
                    self.interactive_preview_requested(),
                ) =>
            {
                self.toggle_compilation_paused()
            }
            _ => {}
        }
        let root_widget_focused =
            other_text_input_focused && shortcut_viewport == context.viewport_id();
        let edit_command = context.input_mut_for(shortcut_viewport, |input| {
            if root_widget_focused || child_widget_focused {
                return None;
            }
            consume_shortcut_count(input, &shortcuts, |command| {
                matches!(
                    command,
                    AppCommand::Undo
                        | AppCommand::Redo
                        | AppCommand::Cut
                        | AppCommand::Copy
                        | AppCommand::Paste
                        | AppCommand::SelectAll
                )
            })
        });
        if self.tooltip_request.is_some_and(|request| match request {
            TooltipRequest::Caret { key, cursor } => {
                key != self.document().key()
                    || self
                        .last_editor_caret
                        .is_some_and(|caret| caret.char_index != cursor)
            }
            TooltipRequest::Pointer(position) => context.pointer_latest_pos() != Some(position),
        }) {
            self.tooltip_request = None;
        }
        for action in [ShortcutAction::PointerTooltip, ShortcutAction::CaretTooltip] {
            if shortcuts.egui(action).is_some_and(|shortcut| {
                context.input_mut_for(shortcut_viewport, |input| input.consume_shortcut(&shortcut))
            }) {
                self.toggle_keyboard_tooltip(action, context);
            }
        }
        if self.tooltip_request.is_some()
            && context.input_mut_for(shortcut_viewport, |input| {
                input.consume_key(Modifiers::NONE, egui::Key::Escape)
            })
        {
            self.dismiss_keyboard_tooltip(context);
        }
        if self.find_bar.visible
            && shortcut_viewport == context.viewport_id()
            && context.input_mut_for(shortcut_viewport, |input| {
                input.consume_key(Modifiers::NONE, egui::Key::Escape)
            })
        {
            self.find_bar.close();
        }

        if self.preview_visible()
            && let Some(action) = context.input_mut_for(shortcut_viewport, |input| {
                consume_preview_zoom_shortcut(input, &shortcuts)
            })
            && !self.route_preview_zoom(context, action)
        {
            let preview = if self.document().kind().preview_only() {
                &mut self.asset_preview
            } else {
                &mut self.preview
            };
            image_view::request_zoom(preview, action);
        }

        if let Some(delta) = context.input_mut_for(shortcut_viewport, |input| {
            consume_ui_scale_shortcut(input, &shortcuts)
        }) {
            self.adjust_ui_scale(delta, context);
        }

        handle_window_management_shortcuts(context, shortcut_viewport, &shortcuts);
        if shortcuts
            .egui(ShortcutAction::CaptureUi)
            .is_some_and(|shortcut| {
                context.input_mut_for(shortcut_viewport, |input| input.consume_shortcut(&shortcut))
            })
        {
            self.captures.queue_for_viewport(shortcut_viewport);
        }

        // Consume any effective binding which is intentionally unavailable in
        // the current focus/context so it cannot masquerade as a TextEdit
        // built-in. Then remove disabled platform editing chords as well.
        let widget_paste = context.input_mut_for(shortcut_viewport, |input| {
            if root_widget_focused {
                // Keep physical edit chords where they occurred among Text
                // events. Re-appending or prepending them would reorder typing.
                normalize_focused_widget_edit_events(input, &shortcuts)
            } else if child_widget_focused {
                // The child has already painted its physical edits. It owns
                // their normalization and retirement; reading/requeueing them
                // here would replay a stale command on the next child pass.
                consume_shortcut_action(input, &shortcuts, |action| !is_widget_edit_action(action));
                false
            } else {
                consume_shortcut_action(input, &shortcuts, |_| true);
                remove_unhandled_text_edit_builtin_events(input);
                false
            }
        });
        if widget_paste {
            self.request_widget_paste(context, shortcut_viewport);
        }

        if let Some((command, count)) = edit_command {
            if other_text_input_focused {
                self.route_edit_command_to_focused_widget(command, context, shortcut_viewport);
            } else if source_focused || !context.egui_wants_keyboard_input() {
                self.execute_app_command_counted(command, context, frame, count);
            }
        }
    }

    fn request_completions_at_caret(&mut self, context: &egui::Context) {
        if self.reject_read_only_edit(context) {
            return;
        }
        let snapshot = self.editor_snapshot(context);
        if snapshot.cursor.primary.index == snapshot.cursor.secondary.index {
            let cursor = snapshot.cursor.primary.index.0;
            let key = self.document().key();
            let anchor = self
                .last_editor_caret
                .filter(|caret| caret.key == key && caret.char_index == cursor)
                .map(|caret| caret.rect)
                .unwrap_or_else(|| {
                    context
                        .input(|input| input.viewport().inner_rect)
                        .map(|rect| Rect::from_center_size(rect.center(), Vec2::splat(1.0)))
                        .unwrap_or_else(|| Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.0)))
                });
            self.request_editor_completion(cursor, anchor, true);
        } else {
            self.editor_completion = None;
            self.notice = Some(Notice {
                message: "Place the caret at one position to request completions".to_owned(),
                kind: NoticeKind::Info,
            });
        }
    }

    fn toggle_keyboard_tooltip(&mut self, action: ShortcutAction, context: &egui::Context) {
        let interaction_id = tooltip_interaction_id(context);
        let focused = context
            .data(|data| data.get_temp::<TooltipInteractionState>(interaction_id))
            .is_some_and(|state| state.engaged());
        if focused || self.tooltip_request.is_some() {
            self.dismiss_keyboard_tooltip(context);
        } else {
            self.clear_asset_hover();
            self.diagnostic_tooltip = None;
            clear_native_hover_overlay(context);
            let dismissed_id = viewport_scoped_id(context, "dismissed-tooltip-origin");
            let geometry_id = tooltip_geometry_id(context);
            context.data_mut(|data| {
                data.remove::<Rect>(dismissed_id);
                data.remove::<TooltipGeometry>(geometry_id);
                data.remove::<TooltipInteractionState>(interaction_id);
            });
            self.tooltip_request = match action {
                ShortcutAction::CaretTooltip => {
                    let cursor = self.editor_snapshot(context).cursor.primary.index.0;
                    Some(TooltipRequest::Caret {
                        key: self.document().key(),
                        cursor,
                    })
                }
                _ => context.pointer_latest_pos().map(TooltipRequest::Pointer),
            };
            context.request_repaint();
        }
    }

    /// Shortcut capture owns the next key event in whichever native viewport
    /// is active. Consuming it before normal routing prevents the old binding
    /// from firing and keeps the key out of an unrelated text field.
    fn handle_shortcut_capture(
        &mut self,
        context: &egui::Context,
        viewport: egui::ViewportId,
        settings_owner: egui::ViewportId,
    ) -> bool {
        let Some(action) = self.shortcut_editor.capture else {
            return false;
        };
        let event = context.input_mut_for(viewport, take_shortcut_capture_event);
        let Some((key, modifiers)) = event else {
            return true;
        };

        let mut edited = self.settings_snapshot();
        let before = edited.shortcut_overrides.clone();
        if !action.is_contextual() && key == egui::Key::Escape {
            self.shortcut_editor.capture = None;
            self.shortcut_editor.notice = Some("Shortcut capture canceled".to_owned());
        } else if !action.is_contextual() && key == egui::Key::Backspace && !modifiers.any() {
            edited.shortcut_overrides.set(action, None);
            self.shortcut_editor.capture = None;
            self.shortcut_editor.notice = Some(format!("Disabled {}", action.label()));
        } else {
            match ShortcutChord::from_egui_for(
                action,
                KeyboardShortcut::new(modifiers, key),
                ShortcutPlatform::current(),
            ) {
                Ok(chord) => {
                    let displaced = edited.shortcut_overrides.assign(
                        action,
                        chord,
                        ShortcutPlatform::current(),
                    );
                    self.shortcut_editor.capture = None;
                    self.shortcut_editor.notice = Some(displaced.map_or_else(
                        || format!("Changed {}", action.label()),
                        |displaced| {
                            format!(
                                "Changed {}; {} was unassigned to avoid a conflict",
                                action.label(),
                                displaced.label()
                            )
                        },
                    ));
                }
                Err(error) => self.shortcut_editor.notice = Some(error.to_string()),
            }
        }
        if edited.shortcut_overrides != before {
            self.queue_settings(edited, context);
            context.request_repaint_of(settings_owner);
        }
        true
    }

    fn execute_app_command(
        &mut self,
        command: AppCommand,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        self.execute_app_command_counted(command, context, frame, 1);
    }

    fn execute_app_command_counted(
        &mut self,
        command: AppCommand,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
        count: usize,
    ) {
        let input = self.status_input.take();
        if self.settings.status_input {
            let title = command_spec(command).title;
            self.status_input = Some(input.as_ref().map_or_else(
                || title.to_owned(),
                |gesture| format!("{gesture} · {title}"),
            ));
        }
        self.dispatch_editor_command(command, context, frame, count);
        self.status_input = input;
    }

    fn dispatch_editor_command(
        &mut self,
        command: AppCommand,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
        count: usize,
    ) {
        self.auto_pair_input.cancel();
        if self.route_overleaf_command(command, context) {
            return;
        }
        if self.route_overleaf_file_command(command, context) {
            return;
        }
        if self.workspace_chooser_visible
            && focused_input_viewport(context)
                == scoped_child_viewport_id(context, workspace_creation::SALT)
        {
            if command == AppCommand::CloseTab {
                if !self.workspace_creation.busy() {
                    if self.workspace_creation.draft.is_some() {
                        self.workspace_creation.draft = None;
                        self.workspace_creation.edit_events.clear();
                        self.pending_widget_paste = None;
                    } else {
                        self.workspace_chooser_visible = false;
                        crate::window_host::return_focus(context);
                    }
                }
            } else {
                self.route_edit_command_to_focused_widget(
                    command,
                    context,
                    scoped_child_viewport_id(context, workspace_creation::SALT),
                );
            }
            return;
        }
        // Route child/browser edits first. A command aimed at the locked source
        // must still acknowledge rejection before an owned review returns early.
        let source_id = source_editor_id(context);
        if source_mutating_command(command)
            && focused_input_viewport(context) == context.viewport_id()
            && context.memory(|memory| memory.has_focus(source_id))
            && self.reject_read_only_edit(context)
        {
            return;
        }
        if self.overleaf.review.is_some() {
            let viewport = focused_input_viewport(context);
            if viewport != context.viewport_id() {
                self.route_edit_command_to_focused_widget(command, context, viewport);
            } else if command == AppCommand::CloseTab {
                self.close_overleaf_review(context);
            } else if !self.route_edit_command_to_focused_widget(command, context, viewport)
                && self.pdfium_preview_requested()
            {
                self.pdfium_preview.command(command, context, false);
            }
            return;
        }
        if self.history_diff.is_some()
            && command == AppCommand::CloseTab
            && focused_input_viewport(context) == context.viewport_id()
        {
            self.close_history_diff(context);
            return;
        }
        if self.version_history.is_some() {
            let viewport = focused_input_viewport(context);
            if viewport != context.viewport_id() {
                self.route_edit_command_to_focused_widget(command, context, viewport);
            } else if command == AppCommand::CloseTab {
                self.close_version_history(context);
            } else if command == AppCommand::PrintPdf {
                self.print_pdf(context, frame);
            } else if command == AppCommand::Find {
                self.open_preview_find(context);
            } else if self.pdfium_preview_requested() {
                self.pdfium_preview.command(command, context, false);
            }
            return;
        }
        if self.tex_refactor.visible() {
            if command == AppCommand::CloseTab {
                self.close_tex_refactor(context);
            } else {
                self.route_tex_refactor_edit_command(
                    command,
                    context,
                    focused_input_viewport(context),
                );
            }
            return;
        }
        if self.diagnostic_fix.visible() {
            if command == AppCommand::CloseTab {
                self.close_diagnostic_fix(context);
            }
            return;
        }
        if self.liquid.visible() {
            if command == AppCommand::CloseTab {
                self.close_liquid(context);
            }
            // Review is read-only: source editing commands must never reach
            // the editor beneath its owned modal window.
            return;
        }
        if let Some(salt) = self.tool_dialog_salt() {
            if command == AppCommand::CloseTab {
                match salt {
                    latexdiff::SALT => self.close_latexdiff(context),
                    tex_documentation::SALT => self.close_tex_documentation(context),
                    citation::SALT => self.close_citation(context),
                    git_setup::SALT => self.close_git_setup(context),
                    window_theme::SALT => self.close_window_theme(context),
                    _ => unreachable!(),
                }
            } else {
                self.route_edit_command_to_focused_widget(
                    command,
                    context,
                    scoped_child_viewport_id(context, salt),
                );
            }
            return;
        }
        if self.table_editor.is_some()
            && focused_input_viewport(context)
                == scoped_child_viewport_id(context, "tiptoptyp-table-editor")
        {
            match command {
                AppCommand::CloseTab => {
                    self.cancel_table_editor(context);
                    return;
                }
                AppCommand::Find | AppCommand::FindReplace => return,
                _ => {}
            }
        }
        if matches!(command, AppCommand::Find | AppCommand::FindReplace)
            && self.problems_focused(context, focused_input_viewport(context))
        {
            if command == AppCommand::Find {
                self.focus_problems_search(context);
            }
            return;
        }
        if matches!(command, AppCommand::Find | AppCommand::FindReplace)
            && self.activity_focused(context, focused_input_viewport(context))
        {
            if command == AppCommand::Find {
                self.focus_activity_search(context);
            }
            return;
        }
        if command == AppCommand::Find && self.open_preview_find(context) {
            return;
        }
        if self.preview_visible()
            && ((self.pdfium_asset_requested()
                && self
                    .pdfium_asset
                    .command(command, context, !self.source_preview_available()))
                || (self.pdfium_preview_requested()
                    && self.pdfium_preview.command(
                        command,
                        context,
                        self.view_mode == ViewMode::Preview,
                    )))
        {
            return;
        }
        if command_spec(command).menu == CommandMenu::File && self.document_flow_busy() {
            self.notice = Some(Notice {
                message: "Finish the current file operation before starting another".to_owned(),
                kind: NoticeKind::Info,
            });
            return;
        }
        if source_mutating_command(command) && self.reject_read_only_edit(context) {
            return;
        }
        if !self.native_command_enabled(command) {
            return;
        }
        match command {
            AppCommand::CommandPalette => self.toggle_command_palette(context),
            AppCommand::LatexDiff => self.begin_latexdiff(context),
            AppCommand::TexDocumentation => self.begin_tex_documentation(None, context),
            AppCommand::ImportCitation => self.begin_citation(context),
            AppCommand::Overleaf => self.begin_overleaf(context),
            AppCommand::RevertTo => self.begin_version_history(context),
            AppCommand::NewTable => self.begin_new_table(context),
            AppCommand::EditTable => {
                let cursor = self.editor_snapshot(context).cursor.primary.index.0;
                if let Some(table) =
                    TableTarget::at(self.document().source(), cursor, self.document().kind())
                {
                    self.begin_table_target(table);
                }
            }
            AppCommand::Settings => self.request_settings(SettingsDestination::Current),
            AppCommand::Help => self.request_settings(SettingsDestination::Help),
            AppCommand::CloseTab => {
                if let Some(id) = self.tabs.active_id() {
                    self.request_close_tab(id, context);
                }
            }
            AppCommand::New => self.new_document(),
            AppCommand::NewFromTemplate => self.begin_template_picker(),
            AppCommand::MakeDemoFile => self.begin_demo_file(frame),
            AppCommand::ComfyPreview => self.toggle_comfy(context),
            AppCommand::NewWindow => {
                self.pending_window_requests
                    .push_back(EditorWindowRequest::New {
                        workspace_root: self.workspace_root.clone(),
                    });
            }
            AppCommand::Open => self.open_dialog(),
            AppCommand::OpenInNewWindow => self.start_open_dialog(frame, true),
            AppCommand::ChangeWorkspaceRoot => self.open_workspace_chooser(),
            AppCommand::Save => {
                self.save_document(frame, context);
            }
            AppCommand::SaveAs => {
                self.save_as(frame);
            }
            AppCommand::Rename => {
                if let Some(path) = self.document().path().clone() {
                    self.begin_rename(path);
                }
            }
            AppCommand::Packages => self.open_package_manager(context),
            AppCommand::WindowTheme => self.open_window_theme(context),
            AppCommand::Git => {
                let opens_explorer = git_command_opens_explorer(self.git.visible);
                if self.git.visible {
                    self.git.visible = false;
                    self.explorer.set_git_reveal(false);
                } else {
                    self.git.open(context, &self.workspace_root);
                    if opens_explorer {
                        // Git is an Explorer subpanel in normal windows. Make
                        // the owning panel visible as part of the command so
                        // invoking View > Git cannot produce an invisible
                        // state when Explorer was previously closed.
                        self.explorer.open();
                        self.explorer.set_git_reveal(true);
                    }
                }
            }
            AppCommand::ExportPdf => self.export_pdf(frame),
            AppCommand::PrintPdf => self.print_pdf(context, frame),
            AppCommand::Undo | AppCommand::Redo => {
                self.step_editor_history(context, command == AppCommand::Redo, false, count);
            }
            AppCommand::RedoAlternate => self.step_editor_history(context, true, true, 1),
            AppCommand::Cut => self.cut_editor_selection(context),
            AppCommand::Copy => self.copy_editor_selection(context),
            AppCommand::Paste => self.request_editor_paste(context),
            AppCommand::SelectAll => self.select_all_editor(context),
            AppCommand::ToggleComment => self.toggle_comments(context),
            AppCommand::Find => {
                if self.terminal_focused(context, context.viewport_id()) {
                    self.terminal.toggle_find(context);
                    context.request_repaint();
                } else if let Some(section) = self
                    .explorer
                    .focused_section()
                    .filter(|section| self.explorer.panel_visible() && section.searchable())
                {
                    self.explorer.focus_section_search(section);
                    context.request_repaint();
                } else if !self.tabs.is_empty() {
                    self.toggle_find(false, context);
                }
            }
            AppCommand::FindReplace => {
                if self.terminal_focused(context, context.viewport_id()) {
                    self.terminal.open_find();
                    context.request_repaint();
                } else if !self.tabs.is_empty() {
                    self.toggle_find(true, context);
                }
            }
            AppCommand::Format => self.request_format_document(),
            AppCommand::FormatTexCodeBlock => self.request_tex_code_block_format(context),
            AppCommand::Autofix => self.begin_autofix(context),
            AppCommand::TexQuickFix => self.open_tex_quick_fix(context),
            AppCommand::CommentUnusedTexLabels
            | AppCommand::UnnumberUnusedTexEquations
            | AppCommand::AddMissingTexLabels => self.begin_tex_file_refactor(
                tex_refactor::Operation::for_file_command(command).expect("TeX file command"),
                context,
            ),
            AppCommand::SyncPreview => {
                let cursor = self.editor_snapshot(context).cursor.primary.index.0;
                self.jump_source_to_preview(cursor);
            }
            AppCommand::Panel => self.toggle_panel(context),
            AppCommand::MaximizePanel => self.toggle_panel_maximized(context),
            AppCommand::Terminal => self.toggle_bottom_panel(PanelTab::Terminal, context),
            AppCommand::Explorer => {
                self.explorer.toggle();
                self.report_action(
                    NoticeKind::Info,
                    if self.explorer.panel_visible() {
                        "Opened Explorer"
                    } else {
                        "Hid Explorer"
                    },
                );
                context.request_repaint();
            }
            AppCommand::CompareUndoVersions => self.compare_undo_versions(context),
            AppCommand::UndoHistory => {
                self.explorer
                    .reveal_section(crate::explorer::ExplorerSection::UndoHistory);
                self.report_action(NoticeKind::Info, "Opened Undo History");
                context.request_repaint();
            }
            AppCommand::Code => {
                self.view_mode = ViewMode::Code;
                self.focus_source_editor(context);
                self.report_action(NoticeKind::Info, "Showing source");
            }
            AppCommand::Split => {
                self.restore_preview_window(context);
                self.view_mode = ViewMode::Split;
                self.report_action(NoticeKind::Info, "Showing source and preview side by side");
            }
            AppCommand::Preview => {
                self.close_history_diff(context);
                self.restore_preview_window(context);
                self.view_mode = ViewMode::Preview;
                self.report_action(NoticeKind::Info, "Showing preview");
            }
        }
    }

    fn process_native_menu_commands(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let focused_viewport = focused_input_viewport(context);
        let mut widget_edit_events = Vec::new();
        while let Some(command) = self.queued_native_menu_commands.pop() {
            if self.tex_quick_fix_native_command(command, context) {
                continue;
            }
            if self.palette_native_command(command, context) {
                continue;
            }
            if focused_viewport == scoped_child_viewport_id(context, "tiptoptyp-popup-overlay")
                && let Some(AppPopup::StatusLog { history, .. }) = &self.app_popup
            {
                match command {
                    AppCommand::CloseTab => {
                        self.close_app_popup();
                        crate::window_host::return_focus(context);
                    }
                    AppCommand::Copy => history.lock().unwrap().copy_selected(context),
                    _ => {}
                }
                continue;
            }
            if focused_viewport == scoped_child_viewport_id(context, snippet_window::SALT) {
                let mut snippets = self.snippet_window.lock().unwrap();
                match command {
                    AppCommand::CloseTab => snippets.request_close(),
                    AppCommand::Find | AppCommand::FindReplace => snippets.request_search_focus(),
                    AppCommand::Save => snippets.request_save(),
                    _ if settings_window::is_widget_edit_command(command) => {
                        snippets.queue_edit_command(command);
                    }
                    _ => {}
                }
                context.request_repaint_of(focused_viewport);
                continue;
            }
            if focused_viewport == scoped_child_viewport_id(context, "tiptoptyp-settings") {
                match command {
                    AppCommand::CloseTab => {
                        self.settings_window.lock().unwrap().request_close();
                        context.request_repaint_of(focused_viewport);
                        continue;
                    }
                    AppCommand::Find | AppCommand::FindReplace => {
                        self.settings_window.lock().unwrap().request_search_focus();
                        context.request_repaint_of(focused_viewport);
                        continue;
                    }
                    _ if settings_window::is_widget_edit_command(command) => {
                        if self
                            .settings_window
                            .lock()
                            .unwrap()
                            .queue_edit_command(command)
                        {
                            context.request_repaint_of(focused_viewport);
                        }
                        continue;
                    }
                    _ => continue,
                }
            }
            if focused_viewport == scoped_child_viewport_id(context, "tiptoptyp-shortcuts") {
                if command == AppCommand::CloseTab {
                    self.close_shortcut_editor(context);
                } else if settings_window::is_widget_edit_command(command)
                    && self.shortcut_editor.capture.is_none()
                {
                    self.route_edit_command_to_focused_widget_into(
                        command,
                        context,
                        focused_viewport,
                        &mut widget_edit_events,
                    );
                }
                continue;
            }
            if self.route_overleaf_command(command, context) {
                continue;
            }
            if self.route_edit_command_to_focused_widget_into(
                command,
                context,
                focused_viewport,
                &mut widget_edit_events,
            ) {
                continue;
            }
            if command == AppCommand::CloseTab
                && focused_viewport == scoped_child_viewport_id(context, "preview-window")
            {
                self.restore_preview_window(context);
            } else {
                let count = match command {
                    AppCommand::Undo | AppCommand::Redo => {
                        1 + self.queued_native_menu_commands.take_repetitions(command)
                    }
                    _ => 1,
                };
                self.execute_app_command_counted(command, context, frame, count);
            }
        }
        // Native requests are FIFO and precede this pass's physical input.
        // Deliver the complete batch once, rather than reversing it by
        // prepending each command independently.
        crate::child_view::deliver_queued_edit_events_to(
            context,
            focused_viewport,
            &mut widget_edit_events,
        );
    }

    fn route_edit_command_to_focused_widget(
        &mut self,
        command: AppCommand,
        context: &egui::Context,
        viewport: egui::ViewportId,
    ) -> bool {
        let mut events = Vec::new();
        let handled =
            self.route_edit_command_to_focused_widget_into(command, context, viewport, &mut events);
        crate::child_view::deliver_queued_edit_events_to(context, viewport, &mut events);
        handled
    }

    fn route_edit_command_to_focused_widget_into(
        &mut self,
        command: AppCommand,
        context: &egui::Context,
        viewport: egui::ViewportId,
        events: &mut Vec<egui::Event>,
    ) -> bool {
        if self.tex_refactor.visible() && settings_window::is_widget_edit_command(command) {
            self.route_tex_refactor_edit_command(command, context, viewport);
            return true;
        }
        if self.route_terminal_edit_command(command, context, viewport) {
            return true;
        }
        if viewport == scoped_child_viewport_id(context, "tiptoptyp-settings")
            && self
                .settings_window
                .lock()
                .unwrap()
                .queue_edit_command(command)
        {
            // Input injected into the previous child pass would be discarded
            // before its next independent paint. Deliver inside that callback.
            context.request_repaint_of(viewport);
            return true;
        }
        let focused = context.memory(|memory| memory.focused());
        let latexdiff_child = self.latexdiff.is_some()
            && viewport == scoped_child_viewport_id(context, latexdiff::SALT);
        let texdoc_child = self.tex_documentation.is_some()
            && viewport == scoped_child_viewport_id(context, tex_documentation::SALT);
        let citation_child = self.citation.is_some()
            && viewport == scoped_child_viewport_id(context, citation::SALT);
        let git_setup_child = self.git_setup.visible()
            && viewport == scoped_child_viewport_id(context, git_setup::SALT);
        let table_child = self.table_editor.is_some()
            && viewport == scoped_child_viewport_id(context, "tiptoptyp-table-editor");
        let rename_child = self.rename_dialog.is_some()
            && viewport == scoped_child_viewport_id(context, "tiptoptyp-rename-overlay");
        let shortcut_editor_child = self.shortcut_editor_visible
            && viewport == scoped_child_viewport_id(context, "tiptoptyp-shortcuts");
        let workspace_child = self.workspace_chooser_visible
            && viewport == scoped_child_viewport_id(context, workspace_creation::SALT);
        let overleaf_file_child = self.overleaf_file_dialog_open()
            && viewport == scoped_child_viewport_id(context, "tiptoptyp-overleaf-file-overlay");
        let find_child = viewport == scoped_child_viewport_id(context, find_bar::VIEWPORT_SALT);
        let controls_child = viewport == scoped_child_viewport_id(context, preview_controls::SALT)
            || viewport
                == crate::child_view::child_viewport_id(
                    scoped_child_viewport_id(context, "preview-window"),
                    preview_controls::SALT,
                );
        if !find_child
            && !controls_child
            && !table_child
            && !latexdiff_child
            && !texdoc_child
            && !citation_child
            && !git_setup_child
            && !rename_child
            && !overleaf_file_child
            && !workspace_child
            && !shortcut_editor_child
            && !self.problems_focused(context, viewport)
            && !self.activity_focused(context, viewport)
            && (focused == Some(source_editor_id(context)) || !context.egui_wants_keyboard_input())
        {
            return false;
        }
        if (find_child
            || controls_child
            || table_child
            || latexdiff_child
            || texdoc_child
            || citation_child
            || git_setup_child
            || rename_child
            || overleaf_file_child
            || workspace_child
            || shortcut_editor_child)
            && viewport != context.viewport_id()
        {
            let event = match command {
                AppCommand::Cut => Some(egui::Event::Cut),
                AppCommand::Copy => Some(egui::Event::Copy),
                AppCommand::Undo | AppCommand::Redo | AppCommand::SelectAll => {
                    standard_text_edit_shortcut(command).map(|shortcut| egui::Event::Key {
                        key: shortcut.logical_key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: shortcut.modifiers,
                    })
                }
                _ => None,
            };
            if let Some(event) = event {
                if workspace_child {
                    self.workspace_creation.edit_events.push(event);
                } else if shortcut_editor_child {
                    self.shortcut_editor.edit_events.push(event);
                } else if overleaf_file_child {
                    self.queue_overleaf_file_edit_event(event);
                } else if rename_child {
                    self.rename_dialog.as_mut().unwrap().edit_events.push(event);
                } else if find_child {
                    self.find_bar.edit_events.push(event);
                } else if latexdiff_child {
                    self.latexdiff.as_mut().unwrap().edit_events.push(event);
                } else if texdoc_child {
                    self.tex_documentation
                        .as_mut()
                        .unwrap()
                        .edit_events
                        .push(event);
                } else if citation_child {
                    self.citation.as_mut().unwrap().edit_events.push(event);
                } else if git_setup_child {
                    self.git_setup.queue_edit_event(event);
                } else if table_child {
                    self.table_edit_events.push(event);
                } else {
                    self.preview_controls.edit_events.push(event);
                }
                context.request_repaint_of(viewport);
                return true;
            }
        }
        match command {
            AppCommand::Cut => events.push(egui::Event::Cut),
            AppCommand::Copy => events.push(egui::Event::Copy),
            AppCommand::Paste => self.request_widget_paste(context, viewport),
            AppCommand::Undo | AppCommand::Redo | AppCommand::SelectAll => {
                if let Some(shortcut) = standard_text_edit_shortcut(command) {
                    events.push(egui::Event::Key {
                        key: shortcut.logical_key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: shortcut.modifiers,
                    });
                }
            }
            // Source-only editing commands must not mutate the document while
            // a find, settings, rename, package, or table field owns focus.
            AppCommand::ToggleComment
            | AppCommand::ComfyPreview
            | AppCommand::Format
            | AppCommand::FormatTexCodeBlock
            | AppCommand::Autofix
            | AppCommand::TexQuickFix
            | AppCommand::RedoAlternate
            | AppCommand::NewTable
            | AppCommand::EditTable => {}
            _ => return false,
        }
        true
    }

    fn request_widget_paste(&mut self, context: &egui::Context, viewport: egui::ViewportId) {
        self.pending_widget_paste = Some(PendingWidgetPaste::new(
            viewport,
            context.cumulative_frame_nr(),
        ));
        context.send_viewport_cmd_to(viewport, egui::ViewportCommand::RequestPaste);
        context.request_repaint_of(viewport);
    }

    fn tool_dialog_salt(&self) -> Option<&'static str> {
        if self.git_setup.visible() {
            Some(git_setup::SALT)
        } else if self.latexdiff.is_some() {
            Some(latexdiff::SALT)
        } else if self.tex_documentation.is_some() {
            Some(tex_documentation::SALT)
        } else if self.citation.is_some() {
            Some(citation::SALT)
        } else if self.window_theme_scope.is_some() {
            Some(window_theme::SALT)
        } else {
            None
        }
    }
    fn tool_dialog_open(&self) -> bool {
        self.tool_dialog_salt().is_some()
    }

    fn document_flow_busy(&self) -> bool {
        self.document_workflow.save_in_flight() || self.document_transaction_busy()
    }

    fn document_transaction_busy(&self) -> bool {
        self.workspace_switch.active() || self.other_document_transaction_busy()
    }

    fn other_document_transaction_busy(&self) -> bool {
        self.document_workflow.is_transaction_busy(
            self.demo.busy()
                || self.workspace_creation.busy()
                || self.workspace_creation.draft.is_some()
                || self.rename_dialog.is_some()
                || self.table_editor.is_some()
                || self.tool_dialog_open()
                || self.version_history.is_some()
                || self.history_diff.is_some()
                || self.overleaf.review.is_some()
                || self.overleaf.sync_modal_open()
                || self.overleaf_file_dialog_open()
                || self.liquid.visible()
                || self.diagnostic_fix.visible()
                || self.tex_refactor.visible(),
            self.pending_tool_picker.is_some(),
        )
    }

    fn set_settings_visible(&mut self, visible: bool) {
        self.settings_visible = visible;
        if visible {
            // A root popup and a child settings window must never compete for
            // native focus. Settings owns transient interaction until closed.
            self.close_app_popup();
        }
    }

    pub(super) fn request_settings(&mut self, destination: SettingsDestination) {
        self.settings_open_request = Some(destination);
        self.close_app_popup();
    }

    pub(crate) fn take_settings_open_request(&mut self) -> Option<SettingsDestination> {
        self.settings_open_request.take()
    }

    pub(crate) fn open_global_settings(
        &mut self,
        context: &egui::Context,
        destination: SettingsDestination,
    ) {
        self.retain_settings_viewport = true;
        self.set_settings_visible(true);
        let child =
            crate::child_view::child_viewport_id(egui::ViewportId::ROOT, "tiptoptyp-settings");
        {
            let mut settings = self.settings_window.lock().unwrap();
            match destination {
                SettingsDestination::Current => {}
                SettingsDestination::Help => settings.ui.open_help(),
                SettingsDestination::Target(target) => {
                    settings.ui.reveal_target(target, context, child)
                }
            }
        }
        context.send_viewport_cmd_to(child, egui::ViewportCommand::Visible(true));
        context.send_viewport_cmd_to(child, egui::ViewportCommand::Minimized(false));
        crate::window_host::focus(context, child, crate::window_host::FocusCause::UserAction);
        context.request_repaint_of(egui::ViewportId::ROOT);
        context.request_repaint_of(child);
    }

    fn open_status_history(&mut self, anchor: Pos2) {
        self.open_app_popup(AppPopup::StatusLog {
            anchor,
            history: Arc::new(Mutex::new(status_history::History::new(&self.status_log))),
        });
    }

    fn open_app_popup(&mut self, mut popup: AppPopup) {
        if let AppPopup::Editor {
            source,
            liquid_selection,
            refactor,
            ..
        } = &mut popup
        {
            *refactor = source
                .and_then(|location| {
                    tex_refactor::Target::capture(self, location, liquid_selection.as_ref())
                })
                .and_then(|target| tex_refactor::MenuTarget::capture(self, target));
        }
        if let AppPopup::GitChunk { chunk, .. } = &popup
            && let Err(error) = self.prepare_document_diff(chunk)
        {
            self.show_file_error(error);
            return;
        }
        self.app_popup_generation = self.app_popup_generation.wrapping_add(1);
        self.app_popup = Some(popup);
        self.app_popup_focus = PopupFocus::default();
    }

    fn close_app_popup(&mut self) {
        self.pending_hunk_popup = None;
        self.app_popup = None;
        self.command_palette_origin = None;
        self.command_palette_edit_events.clear();
        self.app_popup_focus = PopupFocus::default();
    }

    fn close_document_diff(&mut self) {
        self.document_diff = None;
        self.git_editor.chunk = None;
        if matches!(self.app_popup, Some(AppPopup::GitChunk { .. })) {
            self.close_app_popup();
        }
    }

    fn open_find(&mut self, replace: bool) {
        self.editor_completion = None;
        self.find_bar.visible = true;
        self.find_bar.replace_visible |= replace;
        self.find_bar.request_focus();
        if let Some(matched) = self.find_bar.search.selected() {
            self.pending_editor_selection =
                Some(EditorSelection::PreserveFocus(matched.char_range.clone()));
        }
        if !self.view_mode.shows_code() {
            self.view_mode = ViewMode::Split;
        }
    }

    fn toggle_find(&mut self, replace: bool, context: &egui::Context) {
        if self.find_bar.visible
            && (self.find_bar.child_focused || find_bar::has_focus(context))
            && (!replace || self.find_bar.replace_visible)
        {
            self.find_bar.close();
            ChildViewHost::close(context, find_bar::VIEWPORT_SALT);
            crate::window_host::focus(
                context,
                context.viewport_id(),
                crate::window_host::FocusCause::UserAction,
            );
            let editor = source_editor_id(context);
            context.memory_mut(|memory| memory.request_focus(editor));
            self.report_action(NoticeKind::Info, "Closed Find");
        } else {
            self.open_find(replace);
            self.report_action(
                NoticeKind::Info,
                if replace || self.find_bar.replace_visible {
                    "Opened Find and Replace"
                } else {
                    "Opened Find"
                },
            );
        }
    }

    fn adjust_ui_scale(&mut self, delta: i16, context: &egui::Context) {
        let mut edited = self
            .pending_settings
            .clone()
            .unwrap_or_else(|| self.settings.clone());
        edited.ui_scale_percent =
            (i32::from(edited.ui_scale_percent) + i32::from(delta)).clamp(75, 150) as u16;
        let ui_scale_percent = edited.ui_scale_percent;
        self.queue_settings(edited, context);
        apply_ui_scale(context, ui_scale_percent);
        self.presentation.record_ui_scale(ui_scale_percent);
    }

    fn queue_settings(&mut self, settings: AppSettings, context: &egui::Context) {
        settings
            .validate()
            .unwrap_or_else(|error| panic!("Invalid settings publication: {error}"));
        if settings == self.settings {
            self.pending_settings = None;
        } else {
            self.pending_settings = Some(settings);
            context.request_repaint();
        }
    }

    fn prepare_qa_scene(&mut self, context: &egui::Context) {
        let mut qa = std::mem::take(&mut self.qa);
        qa.prepare(self, context);
        self.qa = qa;
    }

    pub(crate) fn set_capture_step(&mut self, step: &UiCaptureStep, context: &egui::Context) {
        let mut qa = std::mem::take(&mut self.qa);
        qa.set_step(self, step, context);
        self.qa = qa;
    }

    fn sync_runtime_settings(&mut self, context: &egui::Context) {
        ChildViewHost::publish_cancel_shortcut(context, &self.settings.shortcut_overrides);
        let scoped = scoped_theme_choice(
            &self.settings,
            &self.workspace_root,
            self.window_theme.as_ref(),
        );
        let has_theme_override = scoped.is_some() || self.theme_override.is_some();
        let theme_request = scoped_theme_request(
            &self.settings,
            context.system_theme(),
            self.theme_override.as_ref(),
            scoped,
        );
        let request = ResolvedPresentationRequest::resolve(
            &self.settings,
            theme_request,
            self.font_catalog_revision,
        );
        let changes = self.presentation.changes(&request);
        if changes.theme || changes.typst_overrides || changes.fonts || changes.ui_scale {
            self.invalidate_parked_panes();
        }
        if changes.preview_preference {
            self.clear_pdf_views();
            if self.document().kind() == DocumentKind::Pdf
                && let Some(path) = self.document().path().clone()
            {
                self.asset_token.advance();
                self.request_asset(path);
            }
        }
        self.preview
            .set_requested_backend(request.preview_preference);

        if changes.ui_scale {
            apply_ui_scale(context, request.ui_scale_percent);
        }
        if changes.fonts {
            let ui_family = self
                .selected_font_family(
                    request.ui_font.path.as_deref(),
                    request.ui_font.family.as_deref(),
                )
                .cloned();
            let code_family = self
                .selected_font_family(
                    request.code_font.path.as_deref(),
                    request.code_font.family.as_deref(),
                )
                .cloned();
            self.font_configuration = theme::configure_editor_fonts(
                context,
                theme::FontRequest {
                    family: ui_family.as_ref(),
                    fallback_path: request.ui_font.path.as_deref().map(Path::new),
                    fallback_face_index: request.ui_font.face_index,
                },
                theme::FontRequest {
                    family: code_family.as_ref(),
                    fallback_path: request.code_font.path.as_deref().map(Path::new),
                    fallback_face_index: request.code_font.face_index,
                },
                request.ui_font.monospace,
                request.ui_font.weight,
                request.code_font.weight,
                self.font_catalog.terminal_symbols(),
            );
            if request.ui_font.path.is_some() && !self.font_configuration.custom_ui_loaded {
                self.notice = Some(Notice {
                    message: "The selected UI font is unavailable; using a fallback".to_owned(),
                    kind: NoticeKind::Error,
                });
            }
            if request.code_font.path.is_some() && !self.font_configuration.custom_editor_loaded {
                self.notice = Some(Notice {
                    message: "The selected code font is unavailable; using a fallback".to_owned(),
                    kind: NoticeKind::Error,
                });
            }
        }
        if changes.theme {
            self.reload_active_theme(context, &request.theme);
        }
        if let Some(active) = &self.imported_theme {
            let viewport = context.viewport_id();
            let preference = active_theme_preference(
                self.settings.interface_theme,
                has_theme_override,
                active.dark_mode,
            );
            if changes.theme
                || changes.fonts
                || theme::window_appearance_for(context, viewport)
                    .is_none_or(|appearance| appearance.preference != preference)
            {
                theme::publish_window_appearance(
                    context,
                    viewport,
                    preference,
                    active.dark_mode,
                    active.palette,
                    self.font_configuration.weighted_ui_loaded,
                );
                if let Some(appearance) = theme::window_appearance_for(context, viewport) {
                    theme::activate_window_appearance(context, &appearance);
                }
            }
        }
        if changes.typst_overrides
            && !changes.theme
            && let Some(active) = &self.imported_theme
        {
            let styles = ResolvedTypstStyles::resolve(
                theme::syntax_palette_from_semantic(active.palette),
                Some(&active.syntect_theme),
                request.typst_overrides.for_dark(active.dark_mode),
            );
            self.highlighter.set_styles(styles);
        }
        let active_interface_theme =
            self.imported_theme
                .as_ref()
                .map_or(context.theme(), |theme| {
                    if theme.dark_mode {
                        egui::Theme::Dark
                    } else {
                        egui::Theme::Light
                    }
                });
        let next_preview_dark =
            self.settings.document_theme.resolve(active_interface_theme) == egui::Theme::Dark;
        let preview_appearance_changed = next_preview_dark != self.preview.dark;
        if preview_appearance_changed {
            self.preview.bump_appearance(next_preview_dark);
        }
        let next_asset_dark = next_preview_dark
            && (self.document().kind() != DocumentKind::Image || self.settings.dark_images);
        if next_asset_dark != self.asset_preview.dark {
            self.asset_preview.bump_appearance(next_asset_dark);
            if self.document().kind() == DocumentKind::Image
                && let Some(path) = self.document().path().clone()
            {
                // Appearance is an image-worker request, never a source edit or build.
                // Keep the resident image visible until the replacement is ready.
                self.asset_token.advance();
                self.request_asset(path);
            }
        }
        let refresh_tools = std::mem::take(&mut self.tool_refresh_requested);
        if refresh_tools || changes.typst {
            let next_typst = resolve_tool(ToolKind::Typst, &request.typst);
            let typst_tool_changed = next_typst != self.typst_tool;
            self.typst_tool = next_typst;
            if typst_tool_changed
                && matches!(
                    self.preview_document_kind(),
                    DocumentKind::Typst | DocumentKind::Markdown
                )
            {
                // This settings phase precedes receiving worker completions.
                let _ = self.compiler.pause(self.preview_document_revision());
                self.preview.content.invalidate();
                self.pdf_output_record_mut().pdf_output.invalidate();
            }
            if refresh_tools || typst_tool_changed {
                self.schedule_compile_now();
            }
        }

        let mut tinymist_service_changed = false;
        if refresh_tools || changes.tinymist {
            let next_tinymist = resolve_tool(ToolKind::Tinymist, &request.tinymist);
            tinymist_service_changed = changes.tinymist || next_tinymist != self.tinymist_tool;
            self.tinymist_tool = next_tinymist;
        }

        if refresh_tools || changes.tex {
            self.tex_tools = crate::tex::tools::TexTools::resolve(&request.tex);
            if refresh_tools && let Some(mut snapshot) = self.tex_service.identity().cloned() {
                snapshot.settings = request.tex.clone();
                snapshot.tools = self.tex_tools.clone();
                self.tex_service.stop();
                self.tex_service
                    .synchronize(snapshot, crate::worker::RepaintTarget::current(context));
            }
            if self.preview_document_kind() == DocumentKind::Tex {
                self.invalidate_tex_build_inputs();
                if !self.settings.tex.build_enabled {
                    self.fail_pending_pdf_output("TeX builds are disabled in Settings");
                    self.fail_pending_print(
                        preview_controls::Target::Source,
                        "TeX builds are disabled in Settings",
                    );
                }
                self.schedule_compile_now();
            }
        }
        if refresh_tools {
            self.capabilities.refresh_tools();
        } else if changes.typst || changes.tinymist || changes.tex {
            self.capabilities.invalidate();
        }

        // Appearance changes update the local preview palette. Only a changed
        // service/backend configuration requires replacing Tinymist.
        if tinymist_restart_required(
            changes.preview_preference,
            tinymist_service_changed,
            refresh_tools,
        ) {
            self.restart_tinymist();
            self.schedule_compile_now();
        }
        self.presentation.commit(request);
    }

    fn reload_active_theme(&mut self, context: &egui::Context, request: &ActiveThemeRequest) {
        let _span = crate::performance::span("theme.reload");
        let (active, error) = load_active_theme_or_fallback(request);
        if (context.theme() == egui::Theme::Dark) != active.dark_mode {
            crate::viewport_fonts::appearance_changed(context);
        }
        self.generic_highlighter
            .set_custom_theme(Some(active.syntect_theme.clone()));
        self.highlighter.set_styles(ResolvedTypstStyles::resolve(
            theme::syntax_palette_from_semantic(active.palette),
            Some(&active.syntect_theme),
            self.settings.typst_overrides.for_dark(active.dark_mode),
        ));
        let name = active.name.as_deref().unwrap_or("Color theme");
        self.notice = if self.snapshot_scene.is_some() {
            None
        } else {
            Some(match error {
                Some(error) => Notice {
                    message: format!("{error}; using {name}"),
                    kind: NoticeKind::Error,
                },
                None => Notice {
                    message: format!("Applied {name}"),
                    kind: NoticeKind::Success,
                },
            })
        };
        self.imported_theme = Some(active);
        context.request_repaint();
    }

    fn poll_file_import(&mut self, context: &egui::Context) {
        match self.file_import.poll() {
            LatestJobPoll::Ready(result) => {
                let FileImportResult {
                    workspace,
                    message,
                    imported,
                    warning,
                    follow_up,
                } = result;
                if workspace != self.workspace_root {
                    return;
                }
                if let Some(path) = imported.last() {
                    self.explorer.select_path(path.clone());
                }
                match follow_up {
                    Some(workspace_actions::FileFollowUp::Open(path)) => {
                        self.queued_open_requests.push_back(path);
                    }
                    Some(workspace_actions::FileFollowUp::Rename(path)) => {
                        if let Some(name) = path.file_name() {
                            self.pending_workspace_dialog = Some((
                                workspace.clone(),
                                RenameDialog {
                                    name: name.to_string_lossy().into_owned(),
                                    path,
                                    focus: true,
                                    create: false,
                                    error: None,
                                    edit_events: Vec::new(),
                                },
                            ));
                        }
                    }
                    Some(workspace_actions::FileFollowUp::Overleaf { profile, paths }) => {
                        self.finish_overleaf_import(profile, paths, context);
                        return;
                    }
                    Some(workspace_actions::FileFollowUp::RetryCreate(dialog)) => {
                        self.pending_workspace_dialog = Some((workspace.clone(), dialog));
                    }
                    None => {}
                }
                let has_warning = warning.is_some();
                let message = warning.map_or_else(
                    || message.clone(),
                    |warning| format!("{message}\n{warning}"),
                );
                self.report_action(
                    if has_warning {
                        NoticeKind::Error
                    } else {
                        NoticeKind::Success
                    },
                    message,
                );
                self.refresh_workspace();
                context.request_repaint();
            }
            LatestJobPoll::Failed(message) => {
                self.show_file_error(message);
                self.refresh_workspace();
            }
            LatestJobPoll::Pending | LatestJobPoll::Idle => {}
        }
        if !self.document_flow_busy()
            && !self.settings_visible
            && context.input(|input| input.viewport().focused != Some(false))
            && let Some((workspace, dialog)) = self.pending_workspace_dialog.take()
            && workspace == self.workspace_root
            && !self.is_overleaf_path(&dialog.path)
        {
            self.rename_dialog = Some(dialog);
            self.rename_overlay_focus = ModalFocus::default();
        }
    }

    fn handle_dropped_file(&mut self, context: &egui::Context) {
        self.poll_file_import(context);
        let id = viewport_scoped_id(context, "file-drop-target");
        let paths: Vec<_> = context.input_mut(|input| {
            std::mem::take(&mut input.raw.dropped_files)
                .into_iter()
                .map(|file| file.path().to_path_buf())
                .collect::<Vec<_>>()
        });
        let file_drag_active = context.input(|input| !input.raw.hovered_files.is_empty());
        let now = context.input(|input| input.time);
        let pointer = file_drop_pointer(context);
        let target = context.data_mut(|data| {
            let current = data.get_temp::<FileDropTarget>(id);
            let remembered = data.get_temp::<RememberedFileDropTarget>(id);
            if remembered
                .as_ref()
                .is_some_and(|target| now - target.seen > 1.0)
                && !file_drag_active
            {
                data.remove::<RememberedFileDropTarget>(id);
            }
            current.or_else(|| {
                remembered
                    .filter(|target| pointer.is_none() && now - target.seen <= 1.0)
                    .map(|target| target.target)
            })
        });
        if !paths.is_empty() {
            context.data_mut(|data| {
                data.remove::<FileDropTarget>(id);
                data.remove::<RememberedFileDropTarget>(id);
            });
            if let Some(target) = target {
                if self.queued_file_drops.len() < 64 {
                    self.queued_file_drops.push_back(PendingFileDrop {
                        workspace: self.workspace_root.clone(),
                        target,
                        paths,
                    });
                } else {
                    self.show_file_error(
                        "Too many pending file drops; wait for imports to finish".into(),
                    );
                }
            }
        }
        if self.document_flow_busy() || self.file_import.is_running() {
            return;
        }
        let Some(PendingFileDrop {
            workspace,
            target,
            paths,
        }) = self.queued_file_drops.pop_front()
        else {
            return;
        };
        if workspace != self.workspace_root {
            self.show_file_error(
                "The workspace changed before this file drop could be processed; drop it again"
                    .into(),
            );
            context.request_repaint();
            return;
        }
        match target {
            FileDropTarget::Editor => {
                self.queued_open_requests.extend(paths);
                context.request_repaint();
            }
            FileDropTarget::Folder(directory) => {
                if self.is_overleaf_path(&directory) {
                    self.import_overleaf_files(directory, paths, context);
                    return;
                }
                let root = self.workspace_root.clone();
                if let Err(error) =
                    self.file_import
                        .start_and_repaint("file-import", context, move || {
                            let mut imported = 0;
                            let mut imported_paths = Vec::new();
                            let mut errors = Vec::new();
                            for path in paths {
                                match crate::workspace::WorkspaceRoot::open(&root)
                                    .and_then(|root| root.directory(&directory))
                                    .and_then(|directory| directory.import(&path))
                                {
                                    Ok(destination) => {
                                        imported += 1;
                                        imported_paths.push(destination);
                                    }
                                    Err(error) => {
                                        errors.push(format!("{}: {error}", path.display()))
                                    }
                                }
                            }
                            let message =
                                format!("Imported {imported} file(s) into {}", directory.display());
                            Ok(FileImportResult {
                                workspace: root,
                                message,
                                imported: imported_paths,
                                warning: (!errors.is_empty()).then(|| errors.join("\n")),
                                follow_up: None,
                            })
                        })
                {
                    self.show_file_error(error);
                }
            }
        }
        if !self.queued_file_drops.is_empty() && !self.file_import.is_running() {
            context.request_repaint();
        }
    }

    fn update_file_drag_pointer(&self, context: &egui::Context) {
        let id = viewport_scoped_id(context, "native-file-drag-pointer");
        context.data_mut(|data| data.remove::<Pos2>(id));
        #[cfg(target_os = "macos")]
        {
            let (hovering, dropped) = context.input(|input| {
                (
                    !input.raw.hovered_files.is_empty(),
                    !input.raw.dropped_files.is_empty(),
                )
            });
            if (hovering || dropped)
                && let Some(pointer) = self
                    .native_window_parent
                    .as_ref()
                    .and_then(|parent| parent.file_drag_pointer(context.zoom_factor()))
            {
                context.data_mut(|data| data.insert_temp(id, pointer));
                if hovering {
                    // Native file drags do not produce pointer-move events.
                    // Poll only during the OS drag, never while idle.
                    context.request_repaint_after(Duration::from_millis(33));
                }
            }
        }
    }

    fn process_open_requests(&mut self, context: &egui::Context) {
        if self.document_flow_busy() {
            return;
        }
        if let Some(path) = self.queued_open_requests.pop_front() {
            self.queue_open_path(path);
        }
        if !self.queued_open_requests.is_empty() {
            context.request_repaint();
        }
    }

    fn queue_open_path(&mut self, path: PathBuf) {
        if let Some(context) = self.overleaf.context.clone()
            && self.intercept_overleaf_path(&path, &context)
        {
            self.workspace_chooser_visible = false;
            return;
        }
        let path = canonical_or_absolute(&path);
        let (action, description) = if path.is_dir() {
            (
                DeferredDocumentAction::OpenFolder(path),
                "opening another workspace",
            )
        } else if path.is_file() {
            (
                DeferredDocumentAction::LoadPath(path),
                "opening another document",
            )
        } else {
            self.show_file_error(format!("{} does not exist", path.display()));
            return;
        };
        self.workspace_chooser_visible = false;
        self.request_document_replacement(action, description);
    }

    fn handle_close_request(&mut self, context: &egui::Context) {
        if self.process_close_pending() {
            context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            return;
        }
        let close_requested = context.input(|input| input.viewport().close_requested())
            || crate::window_host::close_requested(context, context.viewport_id());
        let waiting_id = viewport_scoped_id(context, "overleaf-close-checkpoint");
        let waiting = context.data(|data| data.get_temp::<bool>(waiting_id).unwrap_or(false));
        if (close_requested || waiting)
            && self.snapshot_scene.is_none()
            && (!self.is_dirty_for_close() || self.close_accepted())
        {
            if self.prepare_overleaf_shutdown(context) {
                context.data_mut(|data| data.insert_temp(waiting_id, true));
                context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                context.request_repaint();
                return;
            }
            context.data_mut(|data| data.remove::<bool>(waiting_id));
            if waiting {
                context.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        } else if waiting {
            context.data_mut(|data| data.remove::<bool>(waiting_id));
        }
        if close_request_requires_confirmation(
            close_requested,
            self.is_dirty_for_close(),
            self.close_accepted(),
            self.snapshot_scene.is_some(),
        ) {
            context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.document_workflow.modal().is_none() && !self.document_flow_busy() {
                self.request_document_replacement(
                    DeferredDocumentAction::CloseWindow,
                    "closing tiptoptyp",
                );
                crate::window_host::acknowledge_close(context, context.viewport_id());
            }
        }
    }

    fn new_document(&mut self) {
        self.request_document_replacement(DeferredDocumentAction::New, "creating a new document");
    }

    fn reset_untitled_document(&mut self) {
        self.reset_untitled_document_kind(DocumentKind::Typst);
    }

    fn reset_untitled_document_kind(&mut self, kind: DocumentKind) {
        // Match opening a saved source: a non-buildable launch tab cannot own
        // the preview of the first newly created source document.
        if self.tab_preview_document().is_none_or(|document| {
            LanguageSupport::for_document(document.kind())
                .build
                .is_none()
        }) {
            self.tabs.adopt_active_preview();
        }
        let preserve_preview =
            self.tabs.len() > 1 && self.tabs.active_id() != self.tabs.preview_id();
        let record = self.tabs.current_record_mut();
        record.tex_compile_document = None;
        reset_untitled_buffer(&mut record.document, &mut record.autosave, kind);
        if kind.is_typst() && self.settings.mitex_auto_enable {
            self.document_mut().replace_unprojected_untitled("");
            self.activate_preferred_tex();
        }
        self.reset_transient_editor_state();
        self.clear_preview_for_document(preserve_preview);
        if preserve_preview {
            // A new editor tab must not restart the pinned preview's services.
            if let Err(error) = self.prepare_tab_backings() {
                self.show_file_error(error);
                return;
            }
            let path = self.tinymist_document_path();
            self.reopen_tinymist_current_document(&path, kind);
            self.git_editor.clear_document();
            self.git_editor.request_refresh();
            return;
        }
        self.reset_document_services();
        self.schedule_compile_now();
    }

    fn open_workspace_chooser(&mut self) {
        self.prune_overleaf_workspace_history();
        self.workspace_chooser_visible = true;
    }

    fn open_folder_dialog(&mut self) {
        self.request_document_replacement(
            DeferredDocumentAction::OpenFolderDialog,
            "opening another folder",
        );
    }

    fn native_file_dialog(&mut self, frame: Option<&eframe::Frame>) -> Option<AsyncFileDialog> {
        let dialog = AsyncFileDialog::new();

        #[cfg(any(target_os = "macos", target_os = "windows"))]
        if let Some(parent) = self.native_window_parent.as_ref() {
            return Some(dialog.set_parent(parent));
        }

        if self.window_host.is_root()
            && let Some(frame) = frame
        {
            return Some(dialog.set_parent(frame));
        }

        self.show_file_error("The document window is not available yet; try again".to_owned());
        None
    }

    fn settings_file_dialog(
        &mut self,
        _frame: Option<&eframe::Frame>,
        _context: &egui::Context,
    ) -> Option<AsyncFileDialog> {
        let dialog = AsyncFileDialog::new();

        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            let Some(parent) = crate::native_window::for_viewport(
                _context,
                crate::child_view::child_viewport_id(egui::ViewportId::ROOT, "tiptoptyp-settings"),
            ) else {
                self.show_file_error(
                    "The Settings window is not available yet; try again".to_owned(),
                );
                return None;
            };
            Some(dialog.set_parent(&parent))
        }

        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            Some(if let Some(frame) = _frame {
                dialog.set_parent(frame)
            } else {
                dialog
            })
        }
    }

    fn start_open_folder_dialog(&mut self, frame: Option<&eframe::Frame>) {
        if self.document_workflow.has_dialog() {
            return;
        }
        let Some(dialog) = self.native_file_dialog(frame) else {
            return;
        };
        let mut dialog = dialog.set_title("Open project folder");
        if let Some(directory) = self.current_directory() {
            dialog = dialog.set_directory(directory);
        }
        self.document_workflow.start_dialog(PendingDialog::new(
            DocumentDialogRequest {
                target: DocumentDialogTarget::OpenFolder,
                key: self.document().key(),
            },
            dialog.pick_folder(),
        ));
    }

    fn finish_open_folder_selection(&mut self, folder: PathBuf, context: &egui::Context) {
        if let Some(context) = self.overleaf.context.clone()
            && self.intercept_overleaf_path(&folder, &context)
        {
            return;
        }
        let root = canonical_or_absolute(&folder);
        if !root.is_dir() {
            self.show_file_error(format!("{} is not a folder", root.display()));
            return;
        }
        if root == self.workspace_root {
            return;
        }
        self.request_workspace_switch(workspace_switch::Destination::Local(root), context);
    }

    fn commit_local_workspace(&mut self, root: PathBuf, context: &egui::Context) {
        self.workspace_root = root.clone();
        self.explorer.clear_selection();
        self.workspace = None;
        self.explorer.clear_workspace_filter();
        self.workspace_error = None;
        self.request_workspace_scan(root.clone());
        self.remember_workspace(&root);
        if self
            .document()
            .path()
            .as_ref()
            .is_some_and(|path| path.starts_with(&root))
        {
            if let Some(path) = self.document().path().clone() {
                self.remember_open_document(&path);
            }
            self.reset_document_services();
            if self.preview_processing_enabled() {
                self.schedule_compile_now();
            }
        } else if let Some(path) = remembered_document(&self.settings, &root) {
            if !self.open_workspace_document(path, context) {
                self.finish_workspace_without_document(context);
            }
        } else {
            self.finish_workspace_without_document(context);
        }
        let name = root
            .file_name()
            .unwrap_or(root.as_os_str())
            .to_string_lossy();
        self.report_action(NoticeKind::Success, format!("Switched to workspace {name}"));
    }

    fn finish_workspace_without_document(&mut self, context: &egui::Context) {
        if self.tabs.is_empty() {
            self.empty_workspace(context);
        }
    }

    fn remember_workspace(&mut self, root: &Path) {
        if self.is_overleaf_path(root) && !self.overleaf_persistent_path(root) {
            return;
        }
        self.tracking.history_changed |=
            self.settings.recent_workspaces.first().map(Path::new) != Some(root);
        self.settings.remember_workspace(root);
        self.track_folders();
        if let Some(settings) = &mut self.pending_settings {
            settings.remember_workspace(root);
        }
    }

    fn forget_workspace(&mut self, root: &Path) {
        self.settings.forget_workspace(root);
        if let Some(settings) = &mut self.pending_settings {
            settings.forget_workspace(root);
        }
        self.workspace_history_removals
            .push(normalize_workspace_root(root));
    }

    fn open_dialog(&mut self) {
        self.request_document_replacement(
            DeferredDocumentAction::OpenFileDialog,
            "opening another document",
        );
    }

    fn start_open_dialog(&mut self, frame: Option<&eframe::Frame>, new_window: bool) {
        if self.document_workflow.has_dialog() {
            return;
        }
        let Some(dialog) = self.native_file_dialog(frame) else {
            return;
        };
        let mut dialog = dialog
            .add_filter(
                "Supported documents",
                &[
                    "typ", "tex", "sty", "cls", "ltx", "latex", "bib", "pdf", "txt", "md",
                    "markdown", "rs", "toml", "json", "yaml", "yml", "xml", "html", "css", "js",
                    "ts", "py", "c", "cpp", "h", "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico",
                    "tif", "tiff",
                ],
            )
            .add_filter("Typst documents", &["typ"])
            .add_filter("LaTeX source", crate::document::TEX_SOURCE_EXTENSIONS)
            .add_filter("Markdown documents", &["md", "markdown"])
            .add_filter("PDF documents", &["pdf"]);
        let target = if new_window {
            let title = if cfg!(target_os = "macos") {
                "Open document or folder in new window"
            } else {
                "Open document in new window"
            };
            dialog = dialog.set_title(title);
            DocumentDialogTarget::OpenFileInNewWindow
        } else {
            dialog = dialog
                .add_filter(
                    "Images",
                    &[
                        "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tif", "tiff",
                    ],
                )
                .set_title("Open document");
            DocumentDialogTarget::OpenFile
        };
        if let Some(directory) = self.current_directory() {
            dialog = dialog.set_directory(directory);
        }
        // rfd's combined picker is macOS-only; other platforms use Open folder for directories.
        #[cfg(target_os = "macos")]
        let selection = dialog.pick_file_or_folder();
        #[cfg(not(target_os = "macos"))]
        let selection = dialog.pick_file();
        self.document_workflow.start_dialog(PendingDialog::new(
            DocumentDialogRequest {
                target,
                key: self.document().key(),
            },
            selection,
        ));
    }

    fn load_path(&mut self, path: PathBuf) -> bool {
        if let Some(context) = self.overleaf.context.clone()
            && self.intercept_overleaf_path(&path, &context)
        {
            return false;
        }
        let started = Instant::now();
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.show_file_error(format!("Could not open {}: {error}", path.display()));
                return false;
            }
        };
        let kind = match crate::document::detect_document(&path, &bytes) {
            Ok(kind) => kind,
            Err(error) => {
                if crate::document::supports_path(&path)
                    && crate::document::preview_kind_for_path(&path).is_none()
                    && std::str::from_utf8(&bytes).is_err()
                {
                    self.begin_encoding_import(path, bytes);
                } else {
                    self.show_file_error(error);
                }
                return false;
            }
        };
        let disk_fingerprint = kind.is_editable().then(|| fingerprint(&bytes));
        let source = if kind.is_editable() {
            // DocumentKind::detect already validated UTF-8.
            String::from_utf8(bytes).expect("validated UTF-8 document")
        } else {
            String::new()
        };
        let path = path.canonicalize().unwrap_or(path);
        self.load_prepared_path(path, source, kind, disk_fingerprint, started)
    }

    fn load_prepared_path(
        &mut self,
        path: PathBuf,
        source: String,
        kind: DocumentKind,
        disk_fingerprint: Option<u64>,
        started: Instant,
    ) -> bool {
        let reloading_current_document = self
            .document()
            .path()
            .as_ref()
            .is_some_and(|current| same_path(current, &path));
        let adopt_source_preview = LanguageSupport::for_document(kind).build.is_some()
            && self.tab_preview_document().is_none_or(|document| {
                LanguageSupport::for_document(document.kind())
                    .build
                    .is_none()
            });
        let keep_designated_preview =
            !adopt_source_preview && self.should_keep_designated_preview(&path);
        let preserve_workspace_snapshot = preserve_workspace_snapshot_for_open(
            self.workspace.as_ref().map(WorkspaceTree::root),
            &self.workspace_root,
            &path,
        );
        let retain_tex = reloading_current_document && self.document().config().is_some();
        if !reloading_current_document || kind != self.document().kind() {
            self.tabs.current_record_mut().tex_compile_document = None;
        }
        self.document_mut().replace_loaded_unprojected(
            source,
            path.clone(),
            kind,
            disk_fingerprint,
        );
        if adopt_source_preview {
            self.tabs.adopt_active_preview();
        }
        if (retain_tex || self.settings.mitex_auto_enable) && kind.is_typst() {
            self.activate_preferred_tex();
        }
        self.queue_history_restore();
        let workspace_root = self.workspace_root.clone();
        self.tabs.current_record_mut().workspace = workspace_root.clone();
        self.remember_workspace(&workspace_root);

        self.set_active_autosave_deadline(None);
        self.reset_transient_editor_state();
        self.remember_open_document(&path);
        self.clear_preview_for_document(keep_designated_preview);
        if !preserve_workspace_snapshot {
            self.reset_document_services();
        } else if keep_designated_preview {
            if self.tinymist_sync.generation().is_some() {
                self.reopen_tinymist_current_document(&path, kind);
            } else {
                self.restart_tinymist();
            }
        } else if reloading_current_document
            && kind.is_typst()
            && self.tinymist_sync.generation().is_some()
        {
            // Reloading an externally changed document only needs a fresh LSP
            // document. Keep the running Tinymist workspace and preview alive.
            self.reopen_tinymist_current_document(&path, kind);
        } else {
            self.restart_tinymist();
        }

        let message = completed_action_label("Opened", &self.document().name(), started.elapsed());
        self.report_action(NoticeKind::Success, message);
        if kind.preview_only() {
            self.request_asset(path);
        }
        if self.preview_processing_enabled()
            && (reloading_current_document
                || tabs::switch_needs_compile(
                    keep_designated_preview,
                    self.pdfium_preview_requested(),
                    self.preview.content.pdf().is_some(),
                    matches!(
                        self.preview.status,
                        PreviewStatus::Waiting | PreviewStatus::Compiling
                    ),
                ))
        {
            self.schedule_compile_now();
        } else if !self.source_preview_available() {
            self.preview.status = PreviewStatus::Ready(Duration::ZERO);
        }
        self.git.request_refresh();
        self.git_editor.request_refresh();
        true
    }

    /// Clear transient editor/search state shared by a document transition.
    /// Service restart, preview retention and tab rekeying intentionally stay
    /// with their entry points because those policies are not interchangeable.
    fn reset_transient_editor_state(&mut self) {
        self.vim_editor.reset_document();
        self.document_diff = None;
        self.history_diff = None;
        self.git_editor.chunk = None;
        self.pending_editor_selection = None;
        self.editor_attention = None;
        self.find_bar.search.clear();
    }

    fn save_document(&mut self, frame: Option<&eframe::Frame>, context: &egui::Context) -> bool {
        if !self.document().kind().is_editable() {
            return true;
        }
        if let Some(path) = self.document().path().clone() {
            self.save_to(path, context)
        } else {
            self.save_as(frame)
        }
    }

    fn save_as(&mut self, frame: Option<&eframe::Frame>) -> bool {
        if !self.document().kind().is_editable() {
            return false;
        }
        if self.document_workflow.has_dialog() {
            return false;
        }
        let (kind, name) = crate::workflow::document_save_defaults(self.document());
        let Some(dialog) = self.native_file_dialog(frame) else {
            return false;
        };
        let mut dialog = dialog.set_file_name(name).set_title("Save document");
        if let Some(directory) = self.current_directory() {
            dialog = dialog.set_directory(directory);
        }
        self.document_workflow.start_dialog(PendingDialog::new(
            DocumentDialogRequest {
                target: DocumentDialogTarget::SaveAs { kind },
                key: self.document().key(),
            },
            dialog.save_file(),
        ));
        false
    }

    fn export_pdf(&mut self, frame: Option<&eframe::Frame>) {
        self.choose_pdf_output(frame, PdfWriteIntent::Export);
    }

    fn choose_pdf_output(&mut self, frame: Option<&eframe::Frame>, intent: PdfWriteIntent) {
        if !self.source_preview_available() && self.document().kind() != DocumentKind::Pdf {
            self.notice = Some(Notice {
                message: format!(
                    "{} needs a preview source or an open PDF",
                    intent.dialog_title()
                ),
                kind: NoticeKind::Info,
            });
            return;
        }
        if let Some(pending) = self.document_workflow.pending_export.as_ref() {
            self.notice = Some(Notice {
                message: format!("{} is already queued", pending.intent.dialog_title()),
                kind: NoticeKind::Info,
            });
            return;
        }
        if self.document_workflow.pending_export_dialog.is_some() {
            return;
        }
        let export_source = if self.source_preview_available() {
            Some(self.preview_document_path())
        } else {
            self.document().path().clone()
        };
        let default_name = export_source
            .as_ref()
            .and_then(|path| path.file_stem())
            .map(|stem| format!("{}.pdf", stem.to_string_lossy()))
            .unwrap_or_else(|| "document.pdf".to_owned());
        let Some(dialog) = self.native_file_dialog(frame) else {
            return;
        };
        let mut dialog = dialog
            .add_filter("PDF documents", &["pdf"])
            .set_title(intent.dialog_title())
            .set_file_name(default_name);
        if let Some(directory) = export_source
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(|| self.current_directory())
        {
            dialog = dialog.set_directory(directory);
        }
        // NSSavePanel's synchronous `runModal` spins a nested AppKit loop from
        // inside winit's event callback. Dragging a folder across the panel can
        // then re-enter winit and trigger a non-unwinding panic. The async panel
        // uses a completion handler and is polled by normal egui frames instead.
        self.document_workflow.pending_export_dialog = Some(PendingDialog::new(
            ExportDialogRequest {
                source: self.pdf_output_source(),
                intent,
            },
            dialog.save_file(),
        ));
    }

    fn poll_export_dialog(&mut self, context: &egui::Context) {
        let DialogPoll::Ready { request, selection } =
            poll_dialog(&mut self.document_workflow.pending_export_dialog, context)
        else {
            return;
        };
        if let Some(file) = selection {
            if self.pdf_output_source() == request.source {
                self.finish_pdf_output(file.path().to_path_buf(), request.intent);
            } else {
                self.notice = Some(Notice {
                    message: format!(
                        "{} canceled because its source changed",
                        request.intent.dialog_title()
                    ),
                    kind: NoticeKind::Info,
                });
            }
        }
    }

    fn choose_tool_binary(
        &mut self,
        target: ToolPickerTarget,
        frame: Option<&eframe::Frame>,
        settings_context: &egui::Context,
    ) {
        if self.document_flow_busy() {
            self.notice = Some(Notice {
                message: "Finish the current file operation before browsing for a tool".to_owned(),
                kind: NoticeKind::Info,
            });
            return;
        }
        let title = match target {
            ToolPickerTarget::Typst => "Choose Typst compiler",
            ToolPickerTarget::Tinymist => "Choose Tinymist language server",
            ToolPickerTarget::Tex(_) => "Choose TeX tool",
            ToolPickerTarget::SublimeTheme { dark_mode: false } => {
                "Choose color scheme for light appearance"
            }
            ToolPickerTarget::SublimeTheme { dark_mode: true } => {
                "Choose color scheme for dark appearance"
            }
            ToolPickerTarget::UiFont => "Choose UI font",
            ToolPickerTarget::CodeFont => "Choose code font",
        };
        let Some(dialog) = self.settings_file_dialog(frame, settings_context) else {
            return;
        };
        let mut dialog = dialog.set_title(title);
        if matches!(target, ToolPickerTarget::SublimeTheme { .. }) {
            dialog = dialog.add_filter("Sublime themes", &["tmTheme", "sublime-color-scheme"]);
        }
        if matches!(
            target,
            ToolPickerTarget::UiFont | ToolPickerTarget::CodeFont
        ) {
            dialog = dialog.add_filter("Font files", &["ttf", "otf", "ttc", "otc"]);
        }
        if let Some(directory) = self.current_directory() {
            dialog = dialog.set_directory(directory);
        }
        self.pending_tool_picker = Some(PendingDialog::new(target, dialog.pick_file()));
        settings_context.request_repaint();
    }

    fn poll_tool_picker(&mut self, context: &egui::Context) {
        let DialogPoll::Ready {
            request: target,
            selection,
        } = poll_dialog(&mut self.pending_tool_picker, context)
        else {
            return;
        };
        let Some(file) = selection else {
            return;
        };
        let mut edited = self
            .pending_settings
            .take()
            .unwrap_or_else(|| self.settings.clone());
        let value = file.path().display().to_string();
        match target {
            ToolPickerTarget::Typst => edited.typst.custom_path = value,
            ToolPickerTarget::Tinymist => edited.tinymist.custom_path = value,
            ToolPickerTarget::Tex(tool) => match tool {
                ToolKind::Tectonic => edited.tex.tectonic.custom_path = value,
                ToolKind::Texlab => edited.tex.texlab.custom_path = value,
                ToolKind::Badness => edited.tex.badness.custom_path = value,
                ToolKind::TexFmt => edited.tex.tex_fmt.custom_path = value,
                _ => return,
            },
            ToolPickerTarget::UiFont => {
                if let Err(error) = theme::load_ui_font_bytes(file.path()) {
                    self.notice = Some(Notice {
                        message: error,
                        kind: NoticeKind::Error,
                    });
                    self.pending_settings = Some(edited);
                    context.request_repaint();
                    return;
                }
                edited.ui_font_path = Some(value);
                edited.ui_font_family = None;
                edited.ui_font_face_index = 0;
                edited.ui_font_monospace = false;
                self.notice = Some(Notice {
                    message: "UI font selected; applying it now".to_owned(),
                    kind: NoticeKind::Success,
                });
            }
            ToolPickerTarget::CodeFont => {
                if let Err(error) = theme::load_ui_font_bytes(file.path()) {
                    self.notice = Some(Notice {
                        message: error,
                        kind: NoticeKind::Error,
                    });
                    self.pending_settings = Some(edited);
                    context.request_repaint();
                    return;
                }
                edited.code_font_path = Some(value);
                edited.code_font_family = None;
                edited.code_font_face_index = 0;
                self.notice = Some(Notice {
                    message: "Code font selected; applying it now".to_owned(),
                    kind: NoticeKind::Success,
                });
            }
            ToolPickerTarget::SublimeTheme {
                dark_mode: requested_dark,
            } => {
                let imported = match sublime_theme::import_path(file.path()) {
                    Ok(imported) => imported,
                    Err(error) => {
                        self.notice = Some(Notice {
                            message: format!("Could not import color scheme: {error}"),
                            kind: NoticeKind::Error,
                        });
                        self.pending_settings = Some(edited);
                        context.request_repaint();
                        return;
                    }
                };
                *edited.color_theme_mut(if requested_dark {
                    egui::Theme::Dark
                } else {
                    egui::Theme::Light
                }) = ColorThemeChoice::sublime(value);
                let assigned = if requested_dark { "dark" } else { "light" };
                let name = imported.name.as_deref().unwrap_or("Sublime color scheme");
                self.notice = Some(Notice {
                    message: format!("Imported {name} for {assigned} appearance"),
                    kind: NoticeKind::Success,
                });
            }
        }
        self.pending_settings = Some(edited);
        context.request_repaint();
    }

    fn poll_document_dialog(&mut self, context: &egui::Context) {
        self.poll_document_dialog_inner(context);
        self.finish_document_dispatch();
    }

    fn poll_document_dialog_inner(&mut self, context: &egui::Context) {
        let DialogPoll::Ready { request, selection } =
            self.document_workflow.poll_document_dialog(context)
        else {
            return;
        };
        let target = request.target;
        let key = request.key;
        let Some(file) = selection else {
            self.document_workflow.cancel_continuation();
            self.cancel_workspace_switch(context);
            self.schedule_autosave_if_needed();
            return;
        };
        let path = file.path().to_path_buf();
        if path.is_dir()
            && matches!(
                target,
                DocumentDialogTarget::OpenFile | DocumentDialogTarget::OpenFileInNewWindow
            )
        {
            self.pending_window_requests
                .push_back(EditorWindowRequest::Open(path));
            return;
        }
        match target {
            DocumentDialogTarget::OpenFile => {
                if self.document().epoch() != key.epoch {
                    self.notice = Some(Notice {
                        message: "Open canceled because another document is now active".to_owned(),
                        kind: NoticeKind::Info,
                    });
                } else if self.document().revision() != key.revision {
                    self.request_document_replacement(
                        DeferredDocumentAction::LoadPath(path),
                        "opening the selected document",
                    );
                } else {
                    self.open_tab_path(path, context);
                }
                self.schedule_autosave_if_needed();
            }
            DocumentDialogTarget::OpenFileInNewWindow => {
                self.pending_window_requests
                    .push_back(EditorWindowRequest::Open(path));
            }
            DocumentDialogTarget::OpenFolder => {
                if self.document().epoch() != key.epoch {
                    self.notice = Some(Notice {
                        message: "Open Folder canceled because another document is now active"
                            .to_owned(),
                        kind: NoticeKind::Info,
                    });
                } else if self.document().revision() != key.revision {
                    self.request_document_replacement(
                        DeferredDocumentAction::OpenFolder(path),
                        "opening the selected folder",
                    );
                } else {
                    self.finish_open_folder_selection(path, context);
                }
                self.schedule_autosave_if_needed();
            }
            DocumentDialogTarget::SaveAs { kind } => {
                if self.document().epoch() != key.epoch {
                    self.document_workflow.cancel_continuation();
                    self.notice = Some(Notice {
                        message: "Save As was canceled because another document is now open"
                            .to_owned(),
                        kind: NoticeKind::Error,
                    });
                    self.schedule_autosave_if_needed();
                    return;
                }
                self.save_to(crate::workflow::source_save_path(path, kind), context);
            }
        }
    }

    fn finish_pdf_output(&mut self, mut path: PathBuf, intent: PdfWriteIntent) {
        self.reject_stale_tex_dependencies();
        if let Some(pending) = self.document_workflow.pending_export.as_ref() {
            self.notice = Some(Notice {
                message: format!("{} is already queued", pending.intent.dialog_title()),
                kind: NoticeKind::Info,
            });
            return;
        }
        if path.extension().is_none() {
            path.set_extension("pdf");
        }

        let from_compiler = self.source_preview_available();
        let output_preview = if from_compiler {
            &self.preview
        } else {
            &self.asset_preview
        };
        let requires_new_artifact = pdf_output_requires_new_artifact(
            from_compiler,
            self.compilation_paused,
            self.compile_deadline.is_some(),
            output_preview.status,
        );
        let reusable = pdf_artifact_reusable_for_output(
            output_preview.content.artifact_key(),
            output_preview.content.pdf().is_some(),
            if from_compiler {
                self.preview_document_revision()
            } else {
                self.document().revision()
            },
            requires_new_artifact,
        );
        if from_compiler
            && !reusable
            && self.preview_document_kind() == DocumentKind::Tex
            && !self.settings.tex.build_enabled
        {
            self.notice = Some(Notice {
                message: "Enable TeX builds in Settings → TeX tools before creating this PDF"
                    .into(),
                kind: NoticeKind::Info,
            });
            return;
        }
        self.document_workflow.pending_export = Some(PendingExport {
            automatic_destination: false,
            path,
            source: self.pdf_output_source(),
            intent,
            after_artifact_generation: if from_compiler && !reusable {
                self.preview
                    .content
                    .artifact_key()
                    .map(|key| key.generation)
            } else {
                None
            },
        });
        if reusable {
            self.complete_pending_export();
            return;
        }
        if from_compiler {
            self.report_action(NoticeKind::Info, intent.queued_message());
            self.schedule_compile_now();
        } else {
            self.await_open_pdf_for_export();
        }
    }

    fn complete_pending_export(&mut self) {
        let output_preview = if self.source_preview_available() {
            &self.preview
        } else {
            &self.asset_preview
        };
        let Some(pdf) = output_preview.content.pdf() else {
            return;
        };
        let source = self.pdf_output_source();
        let document_revision = if self.source_preview_available() {
            self.preview_document_revision()
        } else {
            self.document().revision()
        };
        let Some(pending) = take_ready_export(
            &mut self.document_workflow.pending_export,
            source,
            document_revision,
            output_preview.content.artifact_key(),
        ) else {
            return;
        };
        let key = self.pdf_output_key();
        let artifact = output_preview
            .content
            .artifact_key()
            .expect("ready PDF artifact");
        let publication = if pending.intent == PdfWriteIntent::CompileNew {
            crate::private_workspace::AtomicFileWriter::write_new(&pending.path, pdf)
                .map_err(|error| format!("Could not create {}: {error}", pending.path.display()))
        } else {
            atomic_write(&pending.path, pdf)
        };
        match publication {
            Err(error) => {
                self.pdf_output_record_mut()
                    .pdf_output
                    .failed(key, error.clone());
                self.show_file_error(error);
            }
            Ok(tiptoptyp::save_transaction::WriteDurability::Uncertain(error)) => {
                let message = format!(
                    "Wrote {}, but could not confirm disk durability: {error}",
                    pending.path.display()
                );
                self.pdf_output_record_mut()
                    .pdf_output
                    .failed(key, message.clone());
                self.show_file_error(message);
            }
            Ok(tiptoptyp::save_transaction::WriteDurability::Synchronized) => {
                self.pdf_output_record_mut().pdf_output.saved(key, artifact);
                let name = pending
                    .path
                    .file_name()
                    .unwrap_or(pending.path.as_os_str())
                    .to_string_lossy();
                self.report_action(
                    NoticeKind::Success,
                    format!("{} {name}", pending.intent.completed_verb()),
                );
            }
        }
        self.return_to_paused_compilation();
    }

    fn document_action_preserves_source(&self, action: &DeferredDocumentAction) -> bool {
        tabs::opens_tab(action)
            || matches!(
                action,
                DeferredDocumentAction::OpenFolder(_) | DeferredDocumentAction::OpenFolderDialog
            )
    }

    fn request_document_replacement(&mut self, action: DeferredDocumentAction, description: &str) {
        if self.document_flow_busy() {
            return;
        }
        if !matches!(action, DeferredDocumentAction::CloseWindow) {
            self.lifecycle.request_resume();
        }
        if matches!(action, DeferredDocumentAction::CloseWindow) {
            self.tabs.approved.clear();
        }
        let key = self.document().key();
        let dirty = self.document().is_dirty() && !self.document_action_preserves_source(&action);
        let name = self.document().name();
        self.document_workflow
            .queue_replacement(key, dirty, &name, action, description);
    }

    fn present_unsaved_prompt(&mut self, pending: PendingDocumentAction) {
        let key = self.document().key();
        let name = self.document().name();
        self.document_workflow.present_unsaved(key, &name, pending);
    }

    fn execute_pending_document_action(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        self.execute_pending_document_action_inner(context, frame);
        self.finish_document_dispatch();
        self.advance_tab_window_close(context);
        self.advance_workspace_switch(context);
    }

    fn execute_pending_document_action_inner(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let Some(mut pending) = self.document_workflow.take_action() else {
            return;
        };
        if pending.key.epoch != self.document().epoch() {
            self.document_workflow.cancel_continuation();
            self.cancel_workspace_switch(context);
            self.notice = Some(Notice {
                message: "Canceled a stale document action because another document is open"
                    .to_owned(),
                kind: NoticeKind::Info,
            });
            self.schedule_autosave_if_needed();
            return;
        }

        match pending.action {
            DeferredDocumentAction::SaveThen(action) => {
                self.document_workflow.continue_after_save(*action);
                self.save_document(frame, context);
                return;
            }
            DeferredDocumentAction::ForceSave {
                path,
                key,
                expected_disk_fingerprint,
                observed_disk_fingerprint,
            } => {
                let same_document = key.epoch == self.document().epoch()
                    && self
                        .document()
                        .path()
                        .as_ref()
                        .is_some_and(|current| same_path(current, &path))
                    && self.document().disk_fingerprint() == expected_disk_fingerprint;
                if !same_document {
                    self.document_workflow.cancel_continuation();
                    self.notice = Some(Notice {
                        message: "Overwrite canceled because the document changed".to_owned(),
                        kind: NoticeKind::Error,
                    });
                    self.schedule_autosave_if_needed();
                    return;
                }
                let intent = if key.revision != self.document().revision() {
                    SaveIntent::Explicit
                } else {
                    SaveIntent::ExplicitConfirmed {
                        observed: observed_disk_fingerprint,
                    }
                };
                if let Some(tab) = self.tabs.active_id() {
                    self.submit_save(tab, path, intent, true, context);
                }
                return;
            }
            action => pending.action = action,
        }

        if pending.allow_discard {
            if pending.key.revision != self.document().revision() {
                self.present_unsaved_prompt(pending);
                return;
            }
        } else if self.is_dirty() && !self.document_action_preserves_source(&pending.action) {
            self.present_unsaved_prompt(pending);
            return;
        }

        match pending.action {
            DeferredDocumentAction::New => {
                self.new_tab(context);
                self.report_action(NoticeKind::Success, "Created new document");
            }
            DeferredDocumentAction::OpenFileDialog => self.start_open_dialog(frame, false),
            DeferredDocumentAction::OpenFolderDialog => self.start_open_folder_dialog(frame),
            DeferredDocumentAction::CloseWindow => {
                self.approve_tab_window_close();
            }
            DeferredDocumentAction::CloseTab => {
                self.finish_close_tab(context);
            }
            DeferredDocumentAction::LoadPath(path) => {
                self.open_tab_path(path, context);
            }
            DeferredDocumentAction::OpenFolder(path) => {
                self.finish_open_folder_selection(path, context);
            }
            DeferredDocumentAction::ApproveWorkspaceSwitch => self.approve_workspace_switch_tab(),
            DeferredDocumentAction::FollowFileLink {
                path,
                page,
                source_position,
            } => {
                if self.open_tab_path(path, context) {
                    self.apply_file_link_location(page, source_position);
                }
            }
            DeferredDocumentAction::FollowTinymistLocation { path, selection } => {
                if self.open_tab_path(path, context) {
                    self.apply_tinymist_selection(selection.as_ref());
                }
            }
            DeferredDocumentAction::SaveThen(_) | DeferredDocumentAction::ForceSave { .. } => {
                unreachable!("save actions are handled before replacement validation")
            }
        }
        self.schedule_autosave_if_needed();
    }

    fn show_file_error(&mut self, message: String) {
        self.report_action(NoticeKind::Error, message.clone());
        self.document_workflow.present_error(message);
    }

    fn reset_document_services(&mut self) {
        self.auto_pair_input.cancel();
        self.autofix.cancel();
        if !self.lifecycle.allows_document_work() {
            return;
        }
        let root = self.project_root();
        self.workspace = None;
        self.explorer.clear_workspace_filter();
        self.workspace_error = None;
        self.request_workspace_scan(root);
        // Outline, symbols, references, dependencies, and packages are all
        // rooted in the workspace. Clear them synchronously so the Contents
        // sections cannot show paths from the old root while the replacement
        // index is being built.
        self.project_index_job.supersede();
        self.project_index = ProjectIndex::default();
        self.schedule_project_index();
        self.git.request_refresh();
        self.git_editor.request_refresh();
        self.restart_tinymist();
    }

    fn should_keep_designated_preview(&self, _path: &Path) -> bool {
        self.designated_preview_path().is_some()
    }

    /// Switch the active editor document without tearing down the designated
    /// preview document or its native web view. A non-Typst child file has no
    /// current LSP document, but the preview entry remains open and visible in
    /// Split or Preview mode.
    fn reopen_tinymist_current_document(&mut self, path: &Path, kind: DocumentKind) {
        if self.tinymist_sync.generation().is_none() {
            return;
        }
        let input = if kind.is_typst() {
            match crate::tinymist_sync::collect(self.document(), path) {
                Ok(input) => Some(input),
                Err(error) => {
                    self.preview.tinymist_state = ServiceState::Degraded(error);
                    return;
                }
            }
        } else {
            None
        };
        let batch = self.tinymist_sync.switch(
            input,
            self.tabs.len() == 1,
            self.preview.connection.is_ready(),
        );
        if let Err(error) = self.apply_tinymist_sync_batch(batch) {
            self.preview.tinymist_state = ServiceState::Degraded(error);
        }
    }

    fn request_workspace_scan(&mut self, root: PathBuf) {
        if !self.lifecycle.allows_document_work() {
            return;
        }
        self.activity.workspace = crate::activity::Activity::Pending("Scan queued");
        self.activity.watcher = crate::activity::Activity::Running;
        if let Err(error) = self.workspace_service.subscribe(&root) {
            self.activity.watcher = crate::activity::Activity::Failed(error.clone());
            self.activity.workspace = crate::activity::Activity::Failed(error.clone());
            self.workspace_error = Some(format!("Could not start workspace scan: {error}"));
        }
    }

    fn poll_workspace_scan(&mut self, context: &egui::Context) {
        while let Some(event) = self.workspace_service.poll() {
            if matches!(
                &event,
                WorkspaceEvent::PathsChanged(_)
                    | WorkspaceEvent::Error(_)
                    | WorkspaceEvent::VerifyActiveFile
            ) && self.follow_folder_moves(context)
            {
                return;
            }
            if matches!(&event, WorkspaceEvent::Snapshot { .. }) {
                self.overleaf.folder_changed(context);
            }
            match event {
                WorkspaceEvent::Watcher(state) => self.activity.watcher = state,
                WorkspaceEvent::Activity(state) => self.activity.workspace = state,
                WorkspaceEvent::Snapshot {
                    snapshot,
                    scan_serial,
                } => {
                    self.editor_data.invalidate_asset_targets();
                    debug_assert!(scan_serial > 0);
                    self.activity.workspace = crate::activity::Activity::Idle;
                    let font_files = workspace_snapshot_font_files(&snapshot);
                    let should_rescan_fonts = !self.font_catalog_scan.is_running()
                        && snapshot.root == self.font_catalog_root
                        && !self.font_catalog.workspace_files_match(&font_files);
                    let tree_changed = if let Some(workspace) = &mut self.workspace {
                        workspace.apply_shared(snapshot)
                    } else {
                        self.workspace = Some(WorkspaceTree::from_shared(snapshot));
                        true
                    };
                    if tree_changed || self.workspace_error.take().is_some() {
                        self.invalidate_parked_panes();
                    }
                    self.workspace_error = None;
                    if should_rescan_fonts {
                        self.request_font_catalog_scan(context);
                    }
                }
                WorkspaceEvent::PathsChanged(paths) => {
                    self.overleaf.paths_changed(&paths, context);
                    self.editor_data.invalidate_asset_targets();
                    self.invalidate_parked_panes();
                    self.diagnostic_regions.invalidate_files();
                    if self.preview_document_kind() == DocumentKind::Tex
                        && paths
                            .iter()
                            .any(|path| self.project_index.tex_depends_on_changed_path(path))
                    {
                        self.schedule_project_index();
                    }
                    if self
                        .document()
                        .path()
                        .as_ref()
                        .is_some_and(|active| paths.iter().any(|path| same_path(path, active)))
                    {
                        self.poll_external_file_change(context, true);
                    }
                }
                WorkspaceEvent::VerifyActiveFile => {
                    // Includes the shared observer's periodic recovery pass and explicit refresh.
                    self.overleaf.verify_folder(context);
                    self.poll_external_file_change(context, false);
                }
                WorkspaceEvent::Error(error) => {
                    self.activity.workspace = crate::activity::Activity::Failed(error.clone());
                    self.workspace_error = Some(error);
                    self.invalidate_parked_panes();
                }
            }
        }
    }

    fn refresh_workspace(&mut self) {
        self.git.request_refresh();
        self.refresh_workspace_tree();
        if self.preview_document_kind() == DocumentKind::Tex {
            self.schedule_project_index();
        }
    }

    fn refresh_workspace_tree(&mut self) {
        if !self.workspace_service.is_subscribed() {
            let root = self
                .workspace
                .as_ref()
                .map(|workspace| workspace.root().to_owned())
                .unwrap_or_else(|| self.project_root());
            self.request_workspace_scan(root);
        } else {
            self.workspace_service.refresh();
        }
    }

    fn tick_workspace(&mut self, context: &egui::Context) {
        self.poll_workspace_scan(context);
    }

    fn poll_external_file_change(&mut self, context: &egui::Context, force_content_check: bool) {
        if self.local_save.is_running() {
            return;
        }
        if self.tabs.is_empty() {
            return;
        }
        // The Tabs scene intentionally uses two in-memory, never-written
        // fixture documents. They are not externally deleted user files.
        if self.snapshot_scene == Some(UiSnapshotScene::Tabs) {
            return;
        }
        let Some(path) = self.document().path().clone() else {
            return;
        };
        if !self.document().kind().is_editable() {
            return;
        }
        if self.is_overleaf_path(&path) {
            return;
        }
        let stamp = match external_file_stamp(&path) {
            Ok(stamp) => Some(stamp),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return,
        };
        if !force_content_check && stamp.is_some() && stamp == self.external_file_stamp {
            return;
        }
        self.external_file_stamp = stamp;
        let observed = match fs::read(&path) {
            Ok(contents) => ExternalFileObservation::Present(fingerprint(&contents)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                ExternalFileObservation::Missing
            }
            Err(_) => return,
        };
        if matches!(observed, ExternalFileObservation::Present(fingerprint) if Some(fingerprint) == self.document().disk_fingerprint())
        {
            self.external_file_change_notice = None;
            return;
        }
        if self.external_file_change_notice == Some(observed) {
            return;
        }
        self.external_file_change_notice = Some(observed);
        let message = match (observed, self.is_dirty()) {
            (ExternalFileObservation::Missing, true) => format!(
                "{} was deleted outside tiptoptyp; save or discard your edits before recreating it",
                path.display()
            ),
            (ExternalFileObservation::Missing, false) => format!(
                "{} was deleted outside tiptoptyp; save to recreate it or open another file",
                path.display()
            ),
            (ExternalFileObservation::Present(_), true) => format!(
                "{} changed on disk; save or discard your edits before reloading",
                path.display()
            ),
            (ExternalFileObservation::Present(_), false) => {
                if self.load_path(path.clone()) {
                    self.notice = Some(Notice {
                        message: format!("Reloaded {} after an external change", path.display()),
                        kind: NoticeKind::Info,
                    });
                    context.request_repaint();
                }
                return;
            }
        };
        self.notice = Some(Notice {
            message,
            kind: NoticeKind::Error,
        });
        context.request_repaint();
    }

    fn tinymist_document_path(&self) -> PathBuf {
        if self.tabs.uses_designated_preview() && self.document().path().is_none() {
            return self.untitled_tab_path(self.tabs.active_id().expect("non-empty tab set"));
        }
        self.tinymist_sync
            .active_backing
            .as_ref()
            .map(|document| document.path().to_owned())
            .or_else(|| self.document().path().clone())
            .unwrap_or_else(|| self.preview_document_path())
    }

    fn restart_tinymist(&mut self) {
        let transition = self.preview.transition(PreviewTransitionEvent::Restart {
            preserve_surface: false,
        });
        self.apply_preview_transition(transition, None);
    }

    fn restart_tinymist_preserving_preview(&mut self) {
        let transition = self.preview.transition(PreviewTransitionEvent::Restart {
            preserve_surface: true,
        });
        self.apply_preview_transition(transition, None);
    }

    fn restart_tinymist_for_preview_entry(&mut self) {
        let transition = self
            .preview
            .transition(PreviewTransitionEvent::PreviewEntryChanged);
        self.apply_preview_transition(transition, None);
    }

    fn handle_tinymist_failure(&mut self, event: &TinymistEvent, context: &egui::Context) -> bool {
        let transition = self
            .preview
            .transition(PreviewTransitionEvent::Failure(event, Instant::now()));
        if !transition.handled {
            return false;
        }
        self.apply_preview_transition(transition, Some(context));
        true
    }

    fn tick_tinymist_recovery(&mut self, context: &egui::Context) {
        let transition = self
            .preview
            .transition(PreviewTransitionEvent::RecoveryTick(Instant::now()));
        self.apply_preview_transition(transition, Some(context));
    }

    fn apply_preview_transition(
        &mut self,
        transition: PreviewTransition,
        context: Option<&egui::Context>,
    ) {
        for effect in transition.effects {
            match effect {
                PreviewEffect::StopAttempt(generation) => {
                    // The subsequent Stopped event belongs to this attempt;
                    // Recovery rejects it as a duplicate failure.
                    let _ = self.tinymist.stop_workspace(generation);
                }
                PreviewEffect::StopService => self.stop_tinymist_session_io(),
                PreviewEffect::RestartService { preserve_surface } => {
                    self.restart_tinymist_with_handoff(preserve_surface)
                }
                PreviewEffect::SetRefresh {
                    generation,
                    refresh,
                } => {
                    if let Err(error) = self.tinymist.set_preview_refresh(generation, refresh) {
                        self.preview.tinymist_state = ServiceState::Degraded(error.to_string());
                    }
                }
                PreviewEffect::ScheduleCompile => self.schedule_compile_now_io(),
                PreviewEffect::RepaintAfter(delay) => {
                    if let Some(context) = context {
                        context.request_repaint_after(delay);
                    }
                }
                PreviewEffect::DiscardLanguageRequests => {
                    self.activity.completion = None;
                    self.activity.hover = None;
                    self.formatting.cancel();
                    self.editor_completion = None;
                }
            }
        }
    }

    fn stop_tinymist_session(&mut self) {
        let transition = self.preview.transition(PreviewTransitionEvent::Stop);
        self.apply_preview_transition(transition, None);
    }

    fn stop_tinymist_session_io(&mut self) {
        for effect in self.tinymist_sync.stop_effects() {
            if let crate::tinymist_sync::Effect::Close { generation, uri } = effect {
                let _ = self.tinymist.did_close(generation, uri);
            }
        }
        if let Some(generation) = self.tinymist_sync.generation() {
            let _ = self.tinymist.stop_workspace(generation);
        }
        // Keep the private backing alive through didClose, then clean it.
        self.tinymist_sync.finish_stop();
    }

    fn restart_tinymist_with_handoff(&mut self, preserve_preview: bool) {
        if !self.lifecycle.allows_document_work() || self.tabs.is_empty() {
            return;
        }
        self.formatting.cancel();
        self.editor_completion = None;
        let start_preview = self.interactive_preview_requested();
        self.preview_controls.native_outline.clear();
        self.preview.tinymist_preview_enabled = start_preview;
        self.stop_tinymist_session_io();
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let has_webview = self.webview.is_some();
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let has_webview = false;
        let retain_preview_surface = retain_preview_surface_for_restart(
            preserve_preview,
            start_preview,
            self.preview.connection.endpoint().is_some(),
            has_webview,
        );
        self.preview.connection.suspend(retain_preview_surface);
        // Restarting a provider leaves its last published diagnostics visible.
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            self.webview_reload_pending = false;
            if !retain_preview_surface {
                self.discard_webview();
            }
        }
        if !self.document().kind().is_typst() && self.preview_document_kind() != DocumentKind::Typst
        {
            self.preview.tinymist_state =
                ServiceState::Disabled("The selected file is not a Typst document".to_owned());
            self.preview.webview_state =
                ServiceState::Disabled("Binary files use the native preview".to_owned());
            return;
        }
        if !self.tinymist_tool.is_available() {
            let reason = self
                .tinymist_tool
                .fallback_reason
                .clone()
                .unwrap_or_else(|| "Tinymist is unavailable".to_owned());
            self.preview.tinymist_state = ServiceState::Failed(reason.clone());
            self.preview.webview_state = ServiceState::Failed(reason);
            return;
        }
        if let Err(error) = self.prepare_tab_backings() {
            self.preview.tinymist_state = ServiceState::Degraded(error);
            return;
        }
        self.preview.tinymist_state = ServiceState::Starting("Launching Tinymist LSP".to_owned());
        self.preview.webview_state = if !self.preview.requested_backend.is_interactive() {
            ServiceState::Disabled("Interactive preview is not requested".to_owned())
        } else if !cfg!(any(target_os = "macos", target_os = "windows")) {
            ServiceState::Unsupported(
                "Embedded Tinymist preview is currently available on macOS and Windows".to_owned(),
            )
        } else if !start_preview {
            ServiceState::Disabled(
                "Interactive preview is paused while Code view is active".to_owned(),
            )
        } else if retain_preview_surface {
            ServiceState::Ready(
                "Keeping the current preview visible while the pinned entry starts".to_owned(),
            )
        } else {
            ServiceState::Starting("Waiting for Tinymist's preview server".to_owned())
        };
        let tinymist_root = if self.preview_document_kind() == DocumentKind::Typst {
            self.tab_preview_root().to_owned()
        } else {
            self.project_root()
        };
        let mut config = TinymistConfig::new(tinymist_root)
            .with_executable(self.tinymist_tool.program.clone())
            .with_font_paths(self.font_catalog.workspace_directories());
        if let Some(entry_path) = self
            .designated_preview_path()
            .filter(|_| self.preview_document_kind() == DocumentKind::Typst)
        {
            config = config.with_entry_path(entry_path);
        }
        config.command = self.tinymist_tool.command.clone();
        config.configuration = self.settings.tinymist_configuration.clone();
        config.start_preview = start_preview;
        config.preview.partial_rendering =
            self.preview.requested_backend == PreviewPreference::InteractivePartial;
        config.preview.invert_colors = InvertColors::Never;
        config.preview.refresh = tinymist_preview_refresh(self.compilation_paused);
        let source = match self.canonical_document_source() {
            Ok(source) => source,
            Err(error) => {
                self.preview.tinymist_state = ServiceState::Degraded(error);
                return;
            }
        };
        match self.tinymist.start_workspace(config) {
            Ok(generation) => {
                self.preview.recovery.started(generation);
                let version = revision_as_i32(self.document().revision());
                let current_document = if self.document().kind().is_typst() {
                    if let Some(path) = self.document().path().as_deref() {
                        TextDocument::from_path(path, version, source.clone())
                            .map_err(|error| error.to_string())
                    } else if self.tabs.uses_designated_preview() {
                        TextDocument::from_path(
                            &self.untitled_tab_path(
                                self.tabs.active_id().expect("non-empty tab set"),
                            ),
                            version,
                            source.clone(),
                        )
                        .map_err(|error| error.to_string())
                    } else {
                        let source_dir = self
                            .current_directory()
                            .unwrap_or_else(|| self.project_root());
                        match UnsavedTextDocument::create(
                            self.project_root(),
                            source_dir,
                            self.document_name(),
                            &source,
                        ) {
                            Ok(document) => {
                                let text_document = document.text_document(version, source.clone());
                                self.tinymist_sync.active_backing = Some(document);
                                Ok(text_document)
                            }
                            Err(error) => Err(error.to_string()),
                        }
                    }
                } else {
                    self.preview_document_source().and_then(|source| {
                        let path = self.preview_document_path();
                        TextDocument::from_path(&path, version, source.as_ref())
                            .map_err(|error| error.to_string())
                    })
                };
                let current_document = match current_document {
                    Ok(document) => document,
                    Err(error) => {
                        let _ = self.tinymist.stop_workspace(generation);
                        self.preview.tinymist_state = ServiceState::Failed(error.to_string());
                        return;
                    }
                };

                let preview_document = if !self.document().kind().is_typst()
                    || self.current_is_preview_document()
                    || self.preview_document_kind() != DocumentKind::Typst
                {
                    current_document.clone()
                } else {
                    let path = self.preview_document_path();
                    match self.preview_document_source().and_then(|source| {
                        TextDocument::from_path(&path, version, source.as_ref())
                            .map_err(|error| error.to_string())
                    }) {
                        Ok(document) => document,
                        Err(error) => {
                            let _ = self.tinymist.stop_workspace(generation);
                            self.preview.tinymist_state = ServiceState::Failed(error);
                            return;
                        }
                    }
                };

                self.preview.connection.start(generation);
                let preview_key = self
                    .tab_preview_document()
                    .map_or_else(|| self.document().key(), |document| document.key());
                let preview_input = crate::tinymist_sync::VersionedInput {
                    key: preview_key,
                    uri: preview_document.uri,
                    version: preview_document.version,
                    source: preview_document.text,
                };
                let batch =
                    self.tinymist_sync
                        .begin(generation, current_document.uri, preview_input);
                // The first document opened determines startDefaultPreview.
                // Imported/current subfiles are opened after Initialized.
                if let Err(error) = self.apply_tinymist_sync_batch(batch) {
                    self.preview.tinymist_state = ServiceState::Failed(error);
                }
            }
            Err(error) => {
                self.preview.connection.clear_endpoint();
                self.preview.tinymist_state = ServiceState::Failed(error.to_string());
                self.preview.webview_state =
                    ServiceState::Failed("Could not restart the pinned preview".to_owned());
            }
        }
    }

    fn sync_tinymist_change(&mut self) -> Result<(), String> {
        if !self.document().kind().is_typst() {
            return Ok(());
        }
        if self.tinymist_sync.active_backing.is_none()
            && (!self.tinymist_sync.current_open()
                || self.tinymist_sync.generation().is_none()
                || self.tinymist_sync.current_uri().is_none())
        {
            // No source consumer: avoid allocating/copying the document on
            // every keystroke while the language server is unavailable.
            return Ok(());
        }
        let path = self.tinymist_document_path();
        let input = crate::tinymist_sync::collect(self.document(), &path)?;
        let batch = self.tinymist_sync.edit(self.tabs.active_id(), input);
        self.apply_tinymist_sync_batch(batch)
    }

    fn apply_tinymist_sync_batch(
        &mut self,
        mut batch: crate::tinymist_sync::Batch,
    ) -> Result<(), String> {
        let mut source_available = true;
        let mut backings = Vec::new();
        for effect in batch.effects {
            use crate::tinymist_sync::Effect;
            match effect {
                Effect::UpdateBacking(target) => {
                    if let Some(backing) = self.tinymist_sync.backing(target).cloned() {
                        backings.push(backing);
                    }
                }
                Effect::Open {
                    generation,
                    uri,
                    version,
                } => {
                    debug_assert!(
                        source_available,
                        "one source-bearing service effect per batch"
                    );
                    source_available = false;
                    // Initial opens have no UpdateBacking effect, but the
                    // worker must own the mirror before the tab can release it.
                    for backing in self
                        .tinymist_sync
                        .active_backing
                        .iter()
                        .chain(self.tinymist_sync.tab_backings.values())
                        .filter(|backing| backing.uri() == uri)
                    {
                        if !backings
                            .iter()
                            .any(|current| current.uri() == backing.uri())
                        {
                            backings.push(backing.clone());
                        }
                    }
                    self.tinymist
                        .did_open(
                            generation,
                            TextDocument::typst(
                                uri.clone(),
                                version,
                                std::mem::take(&mut batch.source),
                            ),
                            std::mem::take(&mut backings),
                        )
                        .map_err(|error| error.to_string())?;
                    self.tinymist_sync.confirm_open(&uri);
                }
                Effect::Change {
                    generation,
                    uri,
                    version,
                } => {
                    debug_assert!(
                        source_available,
                        "one source-bearing service effect per batch"
                    );
                    source_available = false;
                    self.tinymist
                        .did_change(
                            generation,
                            uri,
                            version,
                            std::mem::take(&mut batch.source),
                            std::mem::take(&mut backings),
                        )
                        .map_err(|error| error.to_string())?;
                }
                Effect::Close { generation, uri } => self
                    .tinymist
                    .did_close(generation, uri)
                    .map_err(|error| error.to_string())?,
            }
        }
        Ok(())
    }

    fn receive_tinymist_events(&mut self, context: &egui::Context) {
        self.receive_tex_events(context);
        while let Some(event) = self.tinymist.try_recv() {
            if self.handle_tinymist_failure(&event, context) {
                continue;
            }
            match event {
                TinymistEvent::CompileStatus {
                    generation,
                    path,
                    status,
                    received,
                } => {
                    if self.tinymist_sync.generation() == Some(generation)
                        && self.preview.recovery.accepts(generation)
                        && self.preview.tinymist_preview_enabled
                        && self.may_run_compilation()
                        && tinymist_status_matches_entry(
                            &path,
                            &self
                                .designated_preview_path()
                                .unwrap_or_else(|| self.tinymist_document_path()),
                            &self.project_root(),
                        )
                    {
                        self.preview
                            .compile_status(generation, path, status, received);
                        self.preview_follow.compiled(generation, status, received);
                    }
                }
                TinymistEvent::Notification {
                    method,
                    params,
                    generation,
                } if method == "tinymist/documentOutline"
                    && self.tinymist_sync.generation() == Some(generation)
                    && self.preview.recovery.accepts(generation) =>
                {
                    self.preview_controls.set_outline(&params);
                    if self.preview_controls.open && self.preview_controls_in_popout() {
                        context.request_repaint_of(scoped_child_viewport_id(
                            context,
                            "preview-window",
                        ));
                    }
                }
                TinymistEvent::Initialized { generation } => {
                    if !self.preview.initialized(generation) {
                        continue;
                    }
                    if !self.tinymist_sync.current_open()
                        && self.tinymist_sync.generation() == Some(generation)
                    {
                        let path = self.tinymist_document_path();
                        let input = match crate::tinymist_sync::collect(self.document(), &path) {
                            Ok(input) => input,
                            Err(error) => {
                                self.preview.tinymist_state = ServiceState::Degraded(error);
                                continue;
                            }
                        };
                        let batch = self.tinymist_sync.switch(Some(input), false, true);
                        if let Err(error) = self.apply_tinymist_sync_batch(batch) {
                            self.preview.tinymist_state = ServiceState::Degraded(error);
                        }
                    }
                    self.sync_parked_tinymist();
                    let document_key = self.document().key();
                    if self.formatting.take_ready_saved_document(
                        document_key,
                        self.tinymist_sync.generation() == Some(generation)
                            && self.tinymist_sync.current_open(),
                    ) {
                        self.request_format_after_manual_save();
                    }
                }
                TinymistEvent::PreviewReady { generation, url } => {
                    #[cfg(any(target_os = "macos", target_os = "windows"))]
                    let reusing_webview = self.webview.is_some();
                    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
                    let reusing_webview = false;
                    match self
                        .preview
                        .preview_ready(generation, &url, reusing_webview)
                    {
                        Ok(true) => {
                            // A replacement server can reuse its predecessor's URL.
                            // Only an accepted endpoint may request this navigation.
                            #[cfg(any(target_os = "macos", target_os = "windows"))]
                            {
                                self.webview_reload_pending = reusing_webview;
                            }
                        }
                        Err(message) => {
                            self.handle_tinymist_failure(
                                &TinymistEvent::Error {
                                    generation,
                                    stage: "preview",
                                    message: message.to_owned(),
                                    fatal: false,
                                },
                                context,
                            );
                        }
                        Ok(false) => {}
                    }
                }
                TinymistEvent::ShowDocument {
                    generation,
                    uri,
                    selection,
                    ..
                } => {
                    if self.tinymist_sync.generation() == Some(generation) {
                        self.follow_tinymist_location(&uri, selection.as_ref());
                    }
                }
                TinymistEvent::PublishDiagnostics {
                    generation,
                    uri,
                    version,
                    diagnostics,
                    ..
                } => {
                    if self.tinymist_sync.generation() == Some(generation) {
                        self.receive_editor_diagnostics(&uri, version, diagnostics);
                    }
                }
                TinymistEvent::Formatted {
                    generation,
                    uri,
                    version,
                    request_token,
                    edits,
                } => {
                    self.receive_formatted_document(
                        context,
                        generation,
                        &uri,
                        version,
                        request_token,
                        edits,
                    );
                }
                TinymistEvent::FormatFailed {
                    generation,
                    uri,
                    version,
                    request_token,
                    message,
                } => {
                    self.receive_formatting_failure(
                        generation,
                        &uri,
                        version,
                        request_token,
                        message,
                    );
                }
                TinymistEvent::Hovered {
                    generation,
                    uri,
                    version,
                    request_token,
                    contents,
                    ..
                } => {
                    if self.activity.hover == Some(request_token) {
                        self.activity.hover = None;
                    }
                    let current_key = self.document().key();
                    let request_key = self.editor_hover.as_ref().and_then(|hover| {
                        hover
                            .accepts_response(&uri, version, request_token)
                            .then_some(hover.key)
                    });
                    let current = request_key.is_some_and(|key| {
                        self.editor_accepts_reply(
                            crate::tinymist_sync::ReplyIdentity {
                                generation,
                                uri: &uri,
                                version,
                                key,
                            },
                            current_key,
                        )
                    });
                    if current
                        && let Some(hover) = &mut self.editor_hover
                        && hover.accepts_response(&uri, version, request_token)
                    {
                        hover.complete_response(
                            &uri,
                            version,
                            request_token,
                            contents.map(Arc::from),
                        );
                    }
                }
                TinymistEvent::Completed {
                    generation,
                    uri,
                    version,
                    request_token,
                    is_incomplete,
                    items,
                } => self.receive_editor_completions(
                    EditorCompletionResponse {
                        generation,
                        uri,
                        version,
                        request_token,
                        is_incomplete,
                        items,
                    },
                    context,
                ),
                TinymistEvent::CompletionFailed {
                    generation,
                    uri,
                    version,
                    request_token,
                    message,
                } => {
                    if self.activity.completion == Some(request_token) {
                        self.activity.completion = None;
                        self.activity.intelligence_error = Some(message.clone());
                    }
                    let matches = self.editor_completion.as_ref().is_some_and(|completion| {
                        completion_response_matches(
                            completion,
                            generation,
                            &uri,
                            version,
                            request_token,
                            self.tinymist_sync.generation(),
                            self.tinymist_sync.current_uri(),
                            revision_as_i32(self.document().revision()),
                        )
                    });
                    if matches {
                        let explicit = self
                            .editor_completion
                            .as_ref()
                            .is_some_and(|completion| completion.explicit);
                        self.editor_completion = None;
                        if explicit {
                            self.notice = Some(Notice {
                                message: format!("Completion failed: {message}"),
                                kind: NoticeKind::Error,
                            });
                        }
                    }
                }
                TinymistEvent::Error { stage, message, .. } => {
                    self.preview.tinymist_state =
                        ServiceState::Degraded(format!("{stage}: {message}"));
                    if self.preview_processing_enabled() {
                        self.schedule_compile_now();
                    }
                }
                _ => {}
            }
        }
    }

    fn receive_web_links(&mut self, context: &egui::Context) {
        if let Some(receiver) = &self.browser_launch {
            match receiver.try_recv() {
                Ok(result) => {
                    self.browser_launch = None;
                    self.notice = Some(match result {
                        Ok(target) => external_link_opened_notice(&target),
                        Err(message) => Notice {
                            message,
                            kind: NoticeKind::Error,
                        },
                    });
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.browser_launch = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let mut handled = std::collections::HashSet::new();
        while let Ok(target) = self.web_link_receiver.try_recv() {
            if handled.insert(target.clone()) {
                self.handle_web_link(&target);
            }
        }
        if !self.preview_source_popped_out() {
            self.receive_web_preview_actions(context);
        }
    }

    fn receive_web_preview_actions(&mut self, context: &egui::Context) {
        let dark = self.preview.dark;
        while let Ok(action) = self.web_action_receiver.try_recv() {
            let focused_before = self.preview_controls.web.focused;
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            if action.contains("preview-link-")
                && let Ok(value) = serde_json::from_str(&action)
            {
                self.web_link_hover(context, &value);
                continue;
            }
            self.handle_web_action(&action);
            if self.preview_controls.web.focused && !focused_before {
                self.claim_native_preview_keyboard(context);
            }
        }
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        self.poll_web_link_hover();
        if self.preview_source_popped_out()
            && (self.preview_controls.return_to_editor || self.preview.dark != dark)
        {
            self.browser_repaint.request_repaint();
        }
        #[cfg(any(target_os = "macos", target_os = "windows", test))]
        if let Some(request) = self.pending_web_preview_menu.take() {
            self.open_web_preview_context_menu(context, request);
        }
    }

    fn claim_native_preview_keyboard(&mut self, context: &egui::Context) {
        let focused = context.memory(|memory| memory.focused());
        if let Some(id) = focused {
            context.memory_mut(|memory| memory.surrender_focus(id));
        }
        self.explorer.clear_keyboard_focus();
        self.editor_completion = None;
    }

    fn handle_web_action(&mut self, action: &str) {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(action) else {
            return;
        };
        if value.get("type").and_then(|v| v.as_str()) == Some("preview-loaded") {
            #[cfg(any(target_os = "macos", target_os = "windows", test))]
            {
                self.pending_web_preview_menu = None;
                if self
                    .app_popup
                    .as_ref()
                    .and_then(AppPopup::preview_source_window)
                    .is_some()
                {
                    self.close_app_popup();
                }
                #[cfg(any(target_os = "macos", target_os = "windows", test))]
                if matches!(
                    self.pending_app_popup_action,
                    Some(AppPopupAction::RevealPreviewSource(_))
                ) {
                    self.pending_app_popup_action = None;
                }
            }
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::reset_renderer();
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            {
                self.webview_style = None;
                self.web_hover = Default::default();
            }
            return;
        }
        #[cfg(target_os = "macos")]
        if value.get("type").and_then(|v| v.as_str()) == Some("preview-zoom-snapshot") {
            if let Some(webview) = self.webview.as_ref() {
                self.webview_snapshot.message(
                    webview,
                    &value,
                    self.interactive_preview_active()
                        && self.settings.preview_zoom_snapshot
                        && self.webview_applied.is_some_and(|state| state.visible()),
                );
            }
            return;
        }
        if !self.interactive_preview_active() {
            return;
        }
        if value.get("type").and_then(|v| v.as_str()) == Some("preview-state") {
            if let Ok(snapshot) = serde_json::from_value(value) {
                self.preview_controls.web = snapshot;
            }
            return;
        }
        let Some(generation) = self.tinymist_sync.generation() else {
            return;
        };
        match value.get("type").and_then(|value| value.as_str()) {
            #[cfg(any(target_os = "macos", target_os = "windows", test))]
            Some("preview-context-menu") => {
                self.pending_web_preview_menu =
                    preview_jump::WebMenuRequest::parse(&value, generation);
            }
            Some("focus-editor") => {
                self.preview_controls.return_to_editor = true;
            }
            Some("invert-preview") if self.preview_controls.web.focused => {
                self.preview.dark = !self.preview.dark;
                let mut edited = self
                    .pending_settings
                    .clone()
                    .unwrap_or_else(|| self.settings.clone());
                edited.document_theme = if self.preview.dark {
                    crate::settings::DocumentTheme::Dark
                } else {
                    crate::settings::DocumentTheme::Light
                };
                self.pending_settings = Some(edited);
            }
            Some("find") => {
                let Some(query) = value.get("query").and_then(|value| value.as_str()) else {
                    return;
                };
                if query.is_empty() {
                    return;
                }
                if self.web_search_query != query {
                    self.web_search_query = query.to_owned();
                    self.web_search_offset = 0;
                }
                let Ok(source) = self.preview_document_source() else {
                    return;
                };
                let Some((scalar, next)) =
                    find_next_preview_source(&source, query, self.web_search_offset)
                else {
                    return;
                };
                self.web_search_offset = next;
                // The pinned Tinymist resolver can miss a span at its leading
                // boundary (notably column zero). Aim just after the first
                // matched Unicode scalar, still inside the matched text.
                let (line, column) = scalar_position_at(&source, ScalarOffset::new(scalar + 1));
                let _ = self.tinymist.scroll_preview(
                    generation,
                    self.preview_document_path(),
                    line,
                    column,
                );
            }
            _ => {}
        }
    }

    fn handle_web_link(&mut self, target: &str) {
        self.follow_preview_link(target);
    }

    fn follow_preview_link(&mut self, target: &str) {
        let directory = if self.source_preview_available() {
            Some(self.preview_source_directory())
        } else {
            self.current_directory()
        };
        self.follow_preview_link_from(target, directory);
    }

    fn follow_preview_link_from(&mut self, target: &str, directory: Option<PathBuf>) {
        if let Some(page) = internal_pdf_page_target(target) {
            self.preview.requested_page =
                Some(page.min(self.preview.content.pages().len().saturating_sub(1)));
            return;
        }

        if let Some(target) = normalize_browser_link_target(target) {
            self.open_external_link(&target);
            return;
        }

        let url = match url::Url::parse(target) {
            Ok(url) => url,
            Err(_) => {
                let Some(directory) = directory else {
                    self.notice = Some(Notice {
                        message: format!("Could not resolve link: {target}"),
                        kind: NoticeKind::Error,
                    });
                    return;
                };
                let Ok(base) = url::Url::from_directory_path(directory) else {
                    return;
                };
                let Ok(url) = base.join(target) else {
                    self.notice = Some(Notice {
                        message: format!("Could not follow malformed link: {target}"),
                        kind: NoticeKind::Error,
                    });
                    return;
                };
                url
            }
        };

        if url.scheme() == "file" {
            self.follow_file_link(&url);
            return;
        }

        if matches!(url.scheme(), "mailto" | "tel") {
            self.open_external_link(url.as_str());
        } else {
            self.notice = Some(Notice {
                message: format!("Unsupported link scheme: {}", url.scheme()),
                kind: NoticeKind::Error,
            });
        }
    }

    /// Follow a Cmd+clicked terminal link: URLs open in the browser, file
    /// locations open with the caret placed at the line.
    fn follow_terminal_link(&mut self, action: crate::terminal::TerminalLinkAction) {
        match action {
            crate::terminal::TerminalLinkAction::OpenUrl(url) => {
                self.open_external_link(&url);
            }
            crate::terminal::TerminalLinkAction::OpenPath { path, line, column } => {
                if !path.is_file() {
                    self.show_file_error(format!("{} does not exist", path.display()));
                    return;
                }
                let position = line.map(|line| (line, column.unwrap_or(1)));
                self.navigate_file_location(path, None, position, "following a terminal link");
            }
        }
    }

    fn open_external_link(&mut self, target: &str) {
        if self.browser_launch.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let target = target.to_owned();
        let repaint = self.browser_repaint.clone();
        match std::thread::Builder::new()
            .name("tiptoptyp-browser-launch".into())
            .spawn(move || {
                let result = open_in_system_browser(&target).map(|()| target);
                let _ = sender.send(result);
                repaint.request_repaint();
            }) {
            Ok(_) => {
                self.browser_launch = Some(receiver);
                self.notice = Some(Notice {
                    message: "Opening link in your browser…".into(),
                    kind: NoticeKind::Info,
                });
            }
            Err(error) => {
                self.notice = Some(Notice {
                    message: format!("Could not start browser launcher: {error}"),
                    kind: NoticeKind::Error,
                });
            }
        }
    }

    fn follow_file_link(&mut self, url: &url::Url) {
        let page = pdf_page_from_url(url);
        let source_position = source_position_from_url(url);
        let Ok(path) = url.to_file_path() else {
            return;
        };
        if !crate::document::supports_path(&path) && path.extension().is_some() {
            self.notice = Some(Notice {
                message: format!("Unsupported linked file: {}", path.display()),
                kind: NoticeKind::Error,
            });
            return;
        }
        self.navigate_file_location(path, page, source_position, "following a document link");
    }

    fn jump_source_to_preview(&mut self, char_index: usize) {
        self.jump_source_to_preview_with_mode(char_index, false);
    }

    fn jump_source_to_preview_with_mode(&mut self, char_index: usize, automatic: bool) {
        // An explicit jump takes precedence over any delayed edit-follow jump.
        self.preview_follow.clear();
        if self.document().kind() == DocumentKind::Tex {
            let (line, column) = line_column_at_char(self.document().source(), char_index);
            if let Some(path) = self.document().path().clone() {
                self.request_synctex(
                    crate::synctex::Query::Source { path, line, column },
                    automatic,
                );
            }
            return;
        }
        if !self.document().kind().is_typst() || !self.interactive_preview_active() {
            return;
        }
        let Some(generation) = self.tinymist_sync.generation() else {
            return;
        };
        let char_index = preview_jump::source_reveal_offset(self.document().source(), char_index);
        let position = if self.document().config().is_none() {
            Some(scalar_position_at(
                self.document().source(),
                ScalarOffset::new(char_index),
            ))
        } else {
            self.document()
                .canonical_snapshot()
                .ok()
                .and_then(|snapshot| {
                    snapshot.canonical_preview_position(ScalarOffset::new(char_index))
                })
        };
        let Some((line, character)) = position else {
            return;
        };
        let path = self.tinymist_document_path();
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            let trace = std::env::var_os("TIPTOPTYP_UI_TRACE").is_some();
            if trace {
                eprintln!(
                    "ui.preview.reveal automatic={automatic} frontend={}",
                    self.webview.is_some()
                );
            }
            if let Some(webview) = &self.webview {
                let script = format!(
                    "window.tiptoptypPreviewRevealIntent?.({}); window.tiptoptypPreviewRevealState?.();",
                    !automatic,
                );
                if trace {
                    let _ = webview.evaluate_script_with_callback(&script, |result| {
                        eprintln!("ui.preview.reveal armed={result}");
                    });
                } else {
                    let _ = webview.evaluate_script(&script);
                }
            }
        }
        if let Err(error) = self
            .tinymist
            .scroll_preview(generation, path, line, character)
        {
            self.notice = Some(Notice {
                message: format!("Could not reveal source in preview: {error}"),
                kind: NoticeKind::Error,
            });
            return;
        }
        if self.view_mode == ViewMode::Code {
            self.view_mode = ViewMode::Split;
        }
        if !automatic {
            self.report_action(
                NoticeKind::Info,
                format!(
                    "Revealing source line {} in preview",
                    line.get() as usize + 1
                ),
            );
        }
    }

    fn preview_visible(&self) -> bool {
        if self.preview_controls.popout.is_some() {
            return !self.tabs.is_empty();
        }
        !self.bottom_panel.is_maximized()
            && !self.tabs.is_empty()
            && preview_visible_for(
                self.document().kind(),
                self.view_mode,
                self.designated_preview_path().is_some(),
            )
    }

    fn preview_document_kind(&self) -> DocumentKind {
        if self.tabs.is_empty() {
            return DocumentKind::Text;
        }
        if self.tabs.uses_designated_preview() {
            self.tab_preview_document()
                .map_or(DocumentKind::Text, |document| document.kind())
        } else {
            self.document().kind()
        }
    }

    fn preview_document_revision(&self) -> u64 {
        self.tab_preview_document()
            .filter(|_| self.tabs.uses_designated_preview())
            .map_or_else(
                || self.document().revision(),
                |document| document.revision(),
            )
    }

    fn preview_language_support(&self) -> LanguageSupport {
        LanguageSupport::for_document(self.preview_document_kind())
    }

    fn compile_button_label(&self) -> &'static str {
        compile_button_label(
            self.preview_language_support().build,
            self.interactive_preview_requested(),
            self.current_tex_build()
                .map_or(self.settings.tex.build_engine, |info| info.engine),
        )
    }

    fn compile_indicator_spinning(&self) -> bool {
        self.snapshot_scene.is_none()
            && matches!(self.status_preview().status, PreviewStatus::Compiling)
    }

    fn live_preview_status_snapshot(&self) -> PreviewStatusSnapshot<'_> {
        self.preview.status_snapshot(
            self.preview_language_support().interactive_preview,
            self.preview_visible(),
            cfg!(any(target_os = "macos", target_os = "windows")),
            self.preview_document_revision(),
        )
    }

    fn preview_status_snapshot(&self) -> PreviewStatusSnapshot<'_> {
        let mut status = self.live_preview_status_snapshot();
        if self.version_pdf_active() {
            status.effective_backend = crate::preview::PreviewBackend::Pdfium;
            status.native_ready = false;
            status.should_attempt_native = false;
        }
        status
    }

    fn interactive_preview_requested(&self) -> bool {
        self.live_preview_status_snapshot().interactive_requested
    }

    fn preview_processing_enabled(&self) -> bool {
        self.source_preview_available()
            && (self.document_workflow.pending_export.is_some()
                || self.print_build_pending()
                || self.live_preview_status_snapshot().effective_backend
                    == crate::preview::PreviewBackend::Pdfium)
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn fail_local_webview(&mut self, message: String) {
        self.discard_webview();
        self.preview.webview_state = ServiceState::Failed(message);
    }

    fn prepare_hidden_preview(&mut self, context: &egui::Context, frame: Option<&eframe::Frame>) {
        // An opened PDF can be visible in Code mode while its designated
        // source preview is hidden and still needs its background preload.
        if self.preview_source_popped_out()
            || (self.view_mode.shows_preview() && !self.bottom_panel.is_maximized())
            || !self.preview_status_snapshot().should_attempt_native
        {
            return;
        }
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        if self.park_hidden_webview_preload() {
            return;
        }
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        if self.webview.is_some()
            && !self.webview_reload_pending
            && self.webview_url.as_deref()
                == self.preview.connection.endpoint().map(url::Url::as_str)
            && self.webview_style == Some(self.preview_webview_style(context))
        {
            return;
        }
        // Prepare the real frontend without showing a child view or changing
        // focus. Child creation leaves application activation with its owner.
        let rect = context.content_rect();
        let Some(native_rect) = egui_rect_to_native(context, rect) else {
            return;
        };
        self.update_webview(
            context,
            frame,
            rect,
            native_rect,
            context.style_of(context.theme()).visuals.panel_fill,
            false,
        );
    }

    fn sync_preview_visibility(&mut self) {
        let visible = self.preview_visible();
        if !visible {
            self.hide_webview();
        }
        let transition = self
            .preview
            .visibility_changed(visible, self.interactive_preview_requested());
        self.apply_preview_transition(transition, None);
    }

    fn receive_editor_diagnostics(
        &mut self,
        uri: &str,
        version: Option<i32>,
        diagnostics: Vec<LspDiagnostic>,
    ) {
        if self.tinymist_sync.current_uri() == Some(uri)
            && version.is_some_and(|version| version != revision_as_i32(self.document().revision()))
        {
            return;
        }
        let mapped = if self.document().config().is_some()
            && self.tinymist_sync.current_uri() == Some(uri)
        {
            if version != Some(revision_as_i32(self.document().revision())) {
                return;
            }
            let Ok(snapshot) = self.document().canonical_snapshot() else {
                return;
            };
            Some(snapshot)
        } else {
            None
        };
        let source = if self.tinymist_sync.preview_uri() == Some(uri) {
            DiagnosticSource::Main
        } else {
            url::Url::parse(uri)
                .ok()
                .and_then(|url| url.to_file_path().ok())
                .map_or(DiagnosticSource::Global, DiagnosticSource::File)
        };
        let mut converted = diagnostics
            .into_iter()
            .map(|diagnostic| {
                let editor_range = mapped
                    .as_ref()
                    .and_then(|snapshot| snapshot.editor_range(diagnostic.range));
                let mut diagnostic = tinymist_diagnostic(diagnostic, source.clone());
                if mapped.is_some() {
                    diagnostic.location = editor_range.map(|range| {
                        let (line, column) =
                            line_column_at_char(self.document().source(), range.start);
                        crate::diagnostics::DiagnosticLocation { line, column }
                    });
                }
                diagnostic
            })
            .collect();
        if self.tinymist_sync.current_uri() == Some(uri) {
            self.activity.diagnostics[0] = Some(self.document().key());
        }
        normalize_diagnostics(&mut converted);
        self.preview.tinymist_diagnostics = converted;
        self.update_tex_diagnostics();
    }

    fn interactive_preview_active(&self) -> bool {
        !self.version_pdf_active() && self.preview_status_snapshot().native_ready
    }

    fn non_preview_fallback_details(&self, system_theme: Option<egui::Theme>) -> Vec<String> {
        non_preview_fallback_details_for(
            &self.settings,
            system_theme,
            &self.typst_tool,
            &self.tinymist_tool,
        )
    }

    fn show_toolbar(&mut self, ui: &mut egui::Ui, frame: Option<&eframe::Frame>) {
        let shortcuts = self.settings.effective_shortcuts();
        #[cfg(target_os = "macos")]
        {
            // The toolbar occupies the native title-bar row. Controls start to
            // the right of the traffic lights, while empty toolbar space stays
            // draggable. A tab title is also a drag target; skip the broad
            // window target while the pointer is over a tab or a tab drag is
            // already in progress, otherwise macOS starts moving the window.
            let pointer_claimed_by_tab = ui.ctx().input(|input| {
                self.tabs
                    .claims_window_drag(input.pointer.latest_pos(), input.pointer.primary_down())
            });
            // AppKit can move a full-size-content window directly, without
            // any egui StartDrag command. Disable that path on hover, before
            // mouse-down, and retain the guard throughout a tab gesture.
            let focused = ui
                .ctx()
                .input(|input| input.viewport().focused == Some(true));
            self.tabs.suppress_native_drag(
                self.native_window_parent.as_ref(),
                pointer_claimed_by_tab && focused,
            );
            if !pointer_claimed_by_tab {
                let drag = ui.interact(
                    ui.max_rect(),
                    ui.id().with("window-title-drag"),
                    Sense::drag(),
                );
                if drag.drag_started() {
                    self.tabs.trace_native_drag(ui.ctx());
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
            }
        }

        ui.horizontal_centered(|ui| {
            theme::apply_compact_control_spacing(ui);

            #[cfg(target_os = "macos")]
            theme::reserve_window_controls(ui);

            let toolbar_width = ui.available_width();
            let compact = toolbar_width < METRICS.toolbar.compact_breakpoint;
            if compact {
                theme::apply_dense_toolbar_spacing(ui);
            }

            if self.snapshot_scene == Some(UiSnapshotScene::WindowColor) {
                crate::window_logo::snapshot_fixture(ui.ctx());
            }
            crate::window_logo::show(ui, &self.captures);
            if self.settings.titlebar_menus {
                self.show_titlebar_menus(ui);
                ui.separator();
            }
            let command_style = if compact {
                crate::settings::ToolbarStyle::Icons
            } else if self.settings.toolbar_style == crate::settings::ToolbarStyle::Text {
                crate::settings::ToolbarStyle::Text
            } else {
                crate::settings::ToolbarStyle::TextAndIcons
            };
            let commands = icons::toolbar_button(
                ui,
                true,
                self.command_palette_visible(),
                UiIcon::Search,
                "Commands",
                command_style,
                false,
            );
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::observe("toolbar.commands", &commands);
            if native_hover_text(
                commands,
                shortcut_tooltip(
                    "Command Palette",
                    &shortcuts,
                    ShortcutAction::CommandPalette,
                ),
            )
            .clicked()
            {
                self.execute_app_command(AppCommand::CommandPalette, ui.ctx(), frame);
            }

            let tex_available = self.tex_mode_available();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.show_layout_toolbar(ui, frame);
                if native_hover_text(
                    icons::toolbar_button(
                        ui,
                        true,
                        false,
                        UiIcon::Spanner,
                        "Settings",
                        self.settings.toolbar_style,
                        false,
                    ),
                    "Open Settings in a separate window",
                )
                .clicked()
                {
                    self.execute_app_command(AppCommand::Settings, ui.ctx(), frame);
                }

                ui.separator();
                let interactive = self.interactive_preview_requested();
                // Tinymist's live preview never produces a PDF artifact, so its
                // toolbar keeps a dedicated PDF export button. CLI builds are
                // themselves PDF-producing; their compile button covers it.
                if interactive {
                    self.show_pdf_output_button(ui, frame, &shortcuts);
                }
                let refresh = icons::toolbar_button(
                    ui,
                    compile_button_enabled(
                        self.source_preview_available(),
                        interactive,
                        self.preview_document_kind(),
                        self.settings.tex.build_enabled,
                    ),
                    false,
                    UiIcon::Compile,
                    self.compile_button_label(),
                    crate::settings::ToolbarStyle::TextAndIcons,
                    self.compile_indicator_spinning(),
                );
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("build.preview", &refresh);
                let build_hint = if interactive {
                    "Refresh live preview"
                } else {
                    "Compile and save PDF"
                };
                if native_hover_text(refresh, build_hint).clicked() {
                    self.refresh_preview(frame);
                }

                if compilation_pause_button_visible(
                    self.preview_language_support().build,
                    interactive,
                ) {
                    let (pause_label, pause_hint) =
                        compilation_toggle_copy(self.compilation_paused);
                    if native_hover_text(
                        icons::toolbar_button(
                            ui,
                            self.source_preview_available(),
                            self.compilation_paused,
                            if self.compilation_paused {
                                UiIcon::Play
                            } else {
                                UiIcon::Pause
                            },
                            pause_label,
                            self.settings.toolbar_style,
                            false,
                        ),
                        shortcut_tooltip(pause_hint, &shortcuts, ShortcutAction::ToggleCompilation),
                    )
                    .clicked()
                    {
                        self.toggle_compilation_paused();
                    }
                }
                if native_hover_text(
                    icons::toolbar_button(
                        ui,
                        !self.tabs.is_empty(),
                        false,
                        UiIcon::Search,
                        "Find",
                        self.settings.toolbar_style,
                        false,
                    ),
                    shortcut_tooltip("Find", &shortcuts, ShortcutAction::Find),
                )
                .clicked()
                {
                    self.execute_app_command(AppCommand::Find, ui.ctx(), frame);
                }

                if tex_available {
                    let active = self.document().config().is_some();
                    let response = ui.selectable_label(active, "auto-miTeX");
                    if response.clicked() {
                        self.set_tex_mode(!active, ui.ctx());
                    }
                    native_hover_text(
                        response,
                        if active {
                            "miTeX is on: dollar math saves as MiTeX calls. Click to turn off."
                        } else {
                            "Use TeX inside dollar math. Saves standard MiTeX calls."
                        },
                    );
                }
                let response = icons::toolbar_button(
                    ui,
                    self.preview_controls_enabled(),
                    self.main_preview_controls_open(),
                    UiIcon::Menu,
                    "Preview controls",
                    self.settings.toolbar_style,
                    false,
                );
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("preview.open", &response);
                if native_hover_text(response, "Show preview controls").clicked() {
                    self.toggle_main_preview_controls();
                }
                let collaborators = self.overleaf_collaborators();
                if let Some((_, Some(action))) =
                    overleaf_presence::badges(ui, &collaborators, self.overleaf_following_peer())
                {
                    self.overleaf_presence_action(action, ui.ctx());
                }
                // Lay out the title last so it gets precisely the space left
                // between the menus and the right-aligned control group.
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    self.show_tabs(ui, frame);
                });
            });
        });
    }

    fn show_titlebar_menus(&mut self, ui: &mut egui::Ui) {
        for (menu, label) in [
            (CommandMenu::File, "File"),
            (CommandMenu::Edit, "Edit"),
            (CommandMenu::View, "View"),
        ] {
            let selected = matches!(
                (menu, &self.app_popup),
                (CommandMenu::File, Some(AppPopup::File { .. }))
                    | (CommandMenu::Edit, Some(AppPopup::Edit { .. }))
                    | (CommandMenu::View, Some(AppPopup::View { .. }))
            );
            let response = ui.selectable_label(selected, label);
            if !response.clicked() {
                continue;
            }
            if selected {
                self.close_app_popup();
            } else {
                let anchor = response.rect.left_bottom();
                self.open_app_popup(match menu {
                    CommandMenu::File => AppPopup::File { anchor },
                    CommandMenu::Edit => AppPopup::Edit { anchor },
                    CommandMenu::View => AppPopup::View { anchor },
                    CommandMenu::Application | CommandMenu::Help => {
                        unreachable!("not a title-bar popup")
                    }
                });
            }
        }
        if ui.button("Help").clicked() {
            self.execute_app_command(AppCommand::Help, ui.ctx(), None);
        }
    }

    fn editor_history_availability(&self, _context: &egui::Context) -> (bool, bool) {
        self.document().history_availability()
    }

    fn queue_editor_particle_action(
        &self,
        context: &egui::Context,
        action: editor_particles::Action,
    ) {
        if !self.settings.editor_effects.enabled
            || !self.settings.editor_effects.effect(action).enabled()
            || self.table_editor.is_some()
            || self.tool_dialog_open()
            || self.version_history.is_some()
            || self.overleaf.review.is_some()
            || !self.document().kind().is_editable()
        {
            return;
        }
        editor_particles::queue(
            context,
            source_editor_id(context),
            self.document().key(),
            if self.document_diff.is_some() {
                editor_particles::View::Diff
            } else {
                editor_particles::View::Source
            },
            action,
        );
    }

    #[cfg(test)]
    fn undo_editor(&mut self, context: &egui::Context, redo: bool) {
        self.step_editor_history(context, redo, false, 1);
    }

    fn step_editor_history(
        &mut self,
        context: &egui::Context,
        redo: bool,
        alternate: bool,
        count: usize,
    ) {
        if self.reject_read_only_edit(context) {
            return;
        }
        self.snippet_session = None;
        if !self.document().kind().is_editable() {
            return;
        }
        let cursor = self.history_cursor(context);
        let previous_key = self.document().key();
        let next = if alternate {
            self.document_mut()
                .redo_alternate(cursor)
                .map(|next| (next, 1))
        } else {
            self.document_mut().history_steps(redo, cursor, count)
        };
        let Some((next, _)) = next else {
            self.report_action(
                NoticeKind::Info,
                if alternate {
                    "No alternate edit to redo"
                } else if redo {
                    "Nothing to redo"
                } else {
                    "Nothing to undo"
                },
            );
            return;
        };
        self.finish_history_move(context, previous_key, next, redo);
        let (prefix, fallback) = if alternate {
            ("Redid alternate edit from", "Redid an alternate edit")
        } else if redo {
            ("Redid to", "Redid the last edit")
        } else {
            ("Undid to", "Undid the last edit")
        };
        self.report_history_restore(prefix, fallback);
    }

    fn history_cursor(&self, context: &egui::Context) -> CCursorRange {
        let length = self.document().source().chars().count();
        egui::text_edit::TextEditState::load(context, source_editor_id(context))
            .and_then(|state| state.cursor.char_range())
            .map_or_else(
                || CCursorRange::one(CCursor::new(length)),
                |cursor| clamp_cursor_range(cursor, length),
            )
    }

    fn jump_editor_history(&mut self, context: &egui::Context, key: DocumentKey, index: usize) {
        if self.document().key() != key || self.reject_read_only_edit(context) {
            return;
        }
        let cursor = self.history_cursor(context);
        if let Some(next) = self.document_mut().jump_history(key, index, cursor) {
            self.auto_pair_input.cancel();
            self.snippet_session = None;
            self.finish_history_move(context, key, next, index != 0);
            self.report_history_restore("Restored edit from", "Restored history state");
        }
    }

    fn report_history_restore(&mut self, prefix: &str, fallback: &str) {
        let message = self
            .document()
            .current_history_entry()
            .and_then(|entry| entry.timestamp)
            .map_or_else(
                || fallback.to_owned(),
                |timestamp| format!("{prefix} {}", version_history::timestamp(timestamp)),
            );
        self.report_action(NoticeKind::Success, message);
    }

    fn finish_history_move(
        &mut self,
        context: &egui::Context,
        previous_key: DocumentKey,
        next: EditorSnapshot,
        redo: bool,
    ) {
        // Restore text and cursor together in both directions. The redo
        // snapshot holds the post-edit caret, including the inserted text.
        let target_cursor = clamp_cursor_range(next.cursor, next.source.chars().count());
        self.store_clamped_editor_cursor(context, target_cursor);
        let range = target_cursor.as_sorted_char_range();
        let editor_id = source_editor_id(context);
        let range = range.start.0..range.end.0;
        self.pending_editor_selection =
            Some(if context.memory(|memory| memory.has_focus(editor_id)) {
                EditorSelection::History(range)
            } else {
                EditorSelection::Focus(range)
            });
        self.document_mut().set_history_reset(false);
        context.memory_mut(|memory| memory.request_focus(editor_id));
        if previous_key != self.document().key() {
            self.history_run
                .moved(previous_key, self.document().key(), Instant::now());
            if self.history_run.deferring(self.document().key()) {
                context.request_repaint_after(history_run::QUIET);
            }
            self.find_bar.search.clear();
            self.mark_edited();
            self.queue_editor_particle_action(
                context,
                if redo {
                    editor_particles::Action::Redo
                } else {
                    editor_particles::Action::Undo
                },
            );
        }
    }

    fn editor_snapshot(&mut self, context: &egui::Context) -> EditorSnapshot {
        self.prepare_editor_source_data();
        let metrics = self.editor_data.source_metrics();
        let cursor = egui::text_edit::TextEditState::load(context, source_editor_id(context))
            .and_then(|state| state.cursor.char_range())
            .unwrap_or_else(|| CCursorRange::one(CCursor::new(metrics.char_count)));
        EditorSnapshot {
            source: self.editor_data.source_snapshot(),
            cursor: clamp_cursor_range(cursor, metrics.char_count),
        }
    }

    fn store_editor_cursor(&self, context: &egui::Context, cursor: CCursorRange) {
        self.store_clamped_editor_cursor(
            context,
            clamp_cursor_range(cursor, self.document().source().chars().count()),
        );
    }

    fn store_clamped_editor_cursor(&self, context: &egui::Context, cursor: CCursorRange) {
        let mut state = egui::text_edit::TextEditState::load(context, source_editor_id(context))
            .unwrap_or_default();
        reset_source_widget_undo(&mut state);
        state.cursor.set_char_range(Some(cursor));
        state.store(context, source_editor_id(context));
    }

    fn selected_editor_chars(&self, context: &egui::Context) -> Option<Range<usize>> {
        let state = egui::text_edit::TextEditState::load(context, source_editor_id(context))?;
        let range = state.cursor.char_range()?.as_sorted_char_range();
        let len = self.document().source().chars().count();
        let range = range.start.0.min(len)..range.end.0.min(len);
        (range.start != range.end).then_some(range)
    }

    fn copy_editor_selection(&mut self, context: &egui::Context) {
        let Some(range) = self.selected_editor_chars(context) else {
            self.report_action(NoticeKind::Info, "Select text to copy");
            return;
        };
        let count = range.len();
        self.prepare_editor_source_data();
        let bytes = self.editor_data.char_range_to_byte(range);
        context.copy_text(self.document().source()[bytes].to_owned());
        self.queue_editor_particle_action(context, editor_particles::Action::Copy);
        let characters = count_label(count, "character", "characters");
        self.report_action(NoticeKind::Success, format!("Copied {characters}"));
    }

    fn cut_editor_selection(&mut self, context: &egui::Context) {
        if self.reject_read_only_edit(context) {
            return;
        }
        if !self.document().kind().is_editable() {
            return;
        }
        let Some(range) = self.selected_editor_chars(context) else {
            self.report_action(NoticeKind::Info, "Select text to cut");
            return;
        };
        let cursor = self.editor_snapshot(context).cursor;
        let bytes = self.editor_data.char_range_to_byte(range.clone());
        context.copy_text(self.document().source()[bytes.clone()].to_owned());
        self.document_mut()
            .edit(cursor, |source| source.replace_range(bytes, ""));
        let editor_id = source_editor_id(context);
        if let Some(mut state) = egui::text_edit::TextEditState::load(context, editor_id) {
            state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(range.start))));
            state.store(context, editor_id);
        }
        context.memory_mut(|memory| memory.request_focus(editor_id));
        self.find_bar.search.clear();
        self.mark_edited();
        self.queue_editor_particle_action(context, editor_particles::Action::Cut);
        let characters = count_label(range.len(), "character", "characters");
        self.report_action(NoticeKind::Success, format!("Cut {characters}"));
    }

    fn request_editor_paste(&mut self, context: &egui::Context) {
        if self.reject_read_only_edit(context) {
            return;
        }
        if self.document().kind().is_editable() {
            if self.document().kind().typesetting_language().is_some()
                && !self.view_mode.shows_code()
            {
                self.view_mode = ViewMode::Split;
            }
            let editor_id = source_editor_id(context);
            context.memory_mut(|memory| memory.request_focus(editor_id));
            self.request_widget_paste(context, context.viewport_id());
        }
    }

    fn select_all_editor(&mut self, context: &egui::Context) {
        let editor_id = source_editor_id(context);
        if let Some(mut state) = egui::text_edit::TextEditState::load(context, editor_id) {
            let count = self.document().source().chars().count();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(0),
                CCursor::new(count),
            )));
            state.store(context, editor_id);
            context.memory_mut(|memory| memory.request_focus(editor_id));
            let characters = count_label(count, "character", "characters");
            self.report_action(NoticeKind::Info, format!("Selected all {characters}"));
        }
    }

    fn toggle_comments(&mut self, context: &egui::Context) {
        if self.reject_read_only_edit(context) {
            return;
        }
        if !self.document().kind().is_editable() {
            return;
        }
        let editor_id = source_editor_id(context);
        let state = egui::text_edit::TextEditState::load(context, editor_id);
        let cursor = state
            .as_ref()
            .and_then(|state| state.cursor.char_range())
            .map_or(0, |range| range.primary.index.0)
            .min(self.document().source().chars().count());
        let selection = state
            .and_then(|state| state.cursor.char_range())
            .map(|range| range.as_sorted_char_range())
            .map(|range| {
                range.start.0.min(self.document().source().chars().count())
                    ..range.end.0.min(self.document().source().chars().count())
            })
            .filter(|range| range.start != range.end);
        let Some(CommentChange {
            source,
            selection: mapped_range,
            lines,
            uncommented,
        }) = toggle_line_comments(
            self.document().source(),
            selection.clone().unwrap_or(cursor..cursor),
            cursor,
            if self.document().kind() == DocumentKind::Tex {
                "% "
            } else {
                "// "
            },
        )
        else {
            self.report_action(NoticeKind::Info, "No lines to comment or uncomment");
            return;
        };
        let before_cursor = self.editor_snapshot(context).cursor;
        self.document_mut()
            .edit(before_cursor, |buffer| *buffer = source);
        self.find_bar.search.clear();
        self.mark_edited();
        let cursor = if let Some(selected) = selection {
            let (anchor, caret) = if cursor == selected.start {
                (mapped_range.end, mapped_range.start)
            } else {
                (mapped_range.start, mapped_range.end)
            };
            CCursorRange::two(CCursor::new(anchor), CCursor::new(caret))
        } else {
            CCursorRange::one(CCursor::new(mapped_range.start))
        };
        self.store_editor_cursor(context, cursor);
        context.memory_mut(|memory| memory.request_focus(editor_id));
        self.queue_editor_particle_action(context, editor_particles::Action::Comment);
        let verb = if uncommented {
            "Uncommented"
        } else {
            "Commented"
        };
        let lines = count_label(lines, "line", "lines");
        self.report_action(NoticeKind::Success, format!("{verb} {lines}"));
    }

    fn request_format_document(&mut self) {
        self.request_format_with_intent(formatting::Intent::Edit);
    }

    fn request_format_with_intent(&mut self, intent: formatting::Intent) {
        if self.source_edit_blocked() {
            return;
        }
        self.formatting.cancel();
        self.activity.format_error = None;
        if self.is_bibliography() {
            self.queue_bibliography_format(intent);
            return;
        }
        if self.document().kind() == DocumentKind::Tex
            || (self.document().config().is_some() && self.settings.tex.embedded_formatting)
        {
            self.request_tex_format(intent);
            return;
        }
        if !self.document().kind().is_typst() {
            return;
        }
        let identity = self
            .preview
            .connection
            .is_ready()
            .then(|| {
                self.tinymist_sync
                    .generation()
                    .zip(self.tinymist_sync.current_uri().map(str::to_owned))
            })
            .flatten();
        let Some((generation, uri)) = identity else {
            self.report_formatting(
                intent,
                NoticeKind::Info,
                "Tinymist is still starting. Try formatting again in a moment.",
            );
            return;
        };
        // Formatting is explicit work: synchronize accumulated edits first.
        if let Err(error) = self.sync_tinymist_change() {
            self.activity.format_error = Some(error.clone());
            self.notice = Some(Notice {
                message: format!("Could not prepare the document for formatting: {error}"),
                kind: NoticeKind::Error,
            });
            return;
        }
        let key = self.document().key();
        let request_token = self.formatting.request(key, intent);
        match self.tinymist.format_document(
            generation,
            uri,
            revision_as_i32(self.document().revision()),
            request_token,
        ) {
            Ok(()) => {
                self.report_formatting(intent, NoticeKind::Info, "Formatting with Tinymist…");
            }
            Err(error) => {
                self.formatting.complete(key, request_token);
                self.activity.format_error = Some(error.to_string());
                self.notice = Some(Notice {
                    message: format!("Could not request formatting: {error}"),
                    kind: NoticeKind::Error,
                });
            }
        }
    }

    fn request_format_after_manual_save(&mut self) {
        if self.is_bibliography() && !self.settings.bibliography.format_on_manual_save {
            return;
        }
        if self.document().kind() == DocumentKind::Tex
            && self.settings.tex.formatter == crate::tex::settings::Formatter::Disabled
        {
            return;
        }
        if self.can_format_document() {
            self.request_format_with_intent(formatting::Intent::Save);
        }
    }

    fn receive_formatting_failure(
        &mut self,
        generation: Generation,
        uri: &str,
        version: i32,
        request_token: u64,
        message: String,
    ) {
        let Some(key) = self.formatting.request_key_for(request_token) else {
            return;
        };
        if !self.editor_accepts_reply(
            crate::tinymist_sync::ReplyIdentity {
                generation,
                uri,
                version,
                key,
            },
            self.document().key(),
        ) {
            return;
        }
        self.finish_formatting_failure(key, request_token, message);
    }

    fn finish_formatting_failure(&mut self, key: DocumentKey, request_token: u64, message: String) {
        if self.formatting.complete(key, request_token).is_none() {
            return;
        }
        self.activity.format_error = Some(message.clone());
        self.notice = Some(Notice {
            message: format!("Formatting failed: {message}"),
            kind: NoticeKind::Error,
        });
    }

    fn receive_formatted_document(
        &mut self,
        context: &egui::Context,
        generation: Generation,
        uri: &str,
        version: i32,
        request_token: u64,
        edits: Vec<LspTextEdit>,
    ) {
        let Some(request_key) = self.formatting.request_key_for(request_token) else {
            return;
        };
        if !self.editor_accepts_reply(
            crate::tinymist_sync::ReplyIdentity {
                generation,
                uri,
                version,
                key: request_key,
            },
            self.document().key(),
        ) {
            return;
        }
        let intent = self
            .formatting
            .complete(request_key, request_token)
            .expect("admitted formatting request");
        self.apply_formatted_document(context, intent, &edits);
    }

    fn apply_formatted_document(
        &mut self,
        context: &egui::Context,
        intent: formatting::Intent,
        edits: &[LspTextEdit],
    ) {
        if self.source_edit_blocked() {
            return;
        }
        self.activity.format_error = None;
        // Badness can consider a heavily padded alignment already formatted.
        if edits.is_empty()
            && !(self.document().kind() == DocumentKind::Tex
                && !self.is_bibliography()
                && crate::tex::whitespace::alignment_candidate(self.document().source()))
        {
            self.report_formatting(intent, NoticeKind::Success, "No formatting changes");
            return;
        }
        let cursor = self.formatting_cursor(context);
        let applied = match self.prepare_protected_format_edits(
            edits,
            ([cursor.primary.index.0, cursor.secondary.index.0]).map(ScalarOffset::new),
        ) {
            Ok(applied) => applied,
            Err(error) => {
                self.notice = Some(Notice {
                    message: format!("The formatter returned invalid edits: {error}"),
                    kind: NoticeKind::Error,
                });
                return;
            }
        };
        self.commit_formatted_document(context, intent, cursor, applied);
    }

    fn formatting_cursor(&mut self, context: &egui::Context) -> CCursorRange {
        if self.document().reset_editor_history {
            CCursorRange::one(CCursor::new(0))
        } else {
            self.editor_snapshot(context).cursor
        }
    }

    fn commit_formatted_document(
        &mut self,
        context: &egui::Context,
        intent: formatting::Intent,
        cursor: CCursorRange,
        applied: tiptoptyp_core::text::AppliedTextEdits,
    ) {
        let mut mapped_cursor = cursor;
        mapped_cursor.primary.index.0 = applied.mapped_offsets[0].get();
        mapped_cursor.secondary.index.0 = applied.mapped_offsets[1].get();
        let formatted = applied.text;
        if formatted == *self.document().source() {
            self.report_formatting(intent, NoticeKind::Success, "No formatting changes");
            return;
        }
        self.pending_editor_selection = None;
        let save_after_format = intent == formatting::Intent::Save;
        self.document_mut()
            .edit(cursor, |source| *source = formatted);
        self.store_editor_cursor(context, mapped_cursor);
        self.document_mut().set_history_reset(false);
        self.find_bar.search.clear();
        self.mark_edited();
        let saved_after_format = if save_after_format {
            if let Some(path) = self.document().path().clone() {
                if !self.save_to_after_format(path, context) {
                    return;
                }
                true
            } else {
                false
            }
        } else {
            false
        };
        self.report_formatting(
            intent,
            NoticeKind::Success,
            if saved_after_format {
                "Formatted document. Saving…"
            } else {
                "Formatted document"
            },
        );
    }

    fn report_formatting(
        &mut self,
        intent: formatting::Intent,
        kind: NoticeKind,
        message: impl Into<String>,
    ) {
        if intent != formatting::Intent::AfterMath || kind == NoticeKind::Error {
            self.report_action(kind, message);
        }
    }

    fn begin_table_editor(&mut self, table: EditableTable) {
        if self.source_edit_blocked() {
            return;
        }
        self.table_edit_events.clear();
        let Some(original_call) =
            char_range_slice(self.document().source(), table.source_range.clone())
        else {
            self.notice = Some(Notice {
                message: "The table changed before it could be opened".to_owned(),
                kind: NoticeKind::Info,
            });
            return;
        };
        self.table_editor = Some(TableEditorDialog::Typst(Box::new(TypstTableEditorDialog {
            table,
            original_call: original_call.to_owned(),
            insertion_prefix: None,
            document_key: self.document().key(),
            focus_first_cell: true,
            ui: Default::default(),
            error: None,
        })));
        self.editor_completion = None;
        self.formatting.cancel();
    }

    fn begin_new_table(&mut self, context: &egui::Context) {
        if self.reject_read_only_edit(context) {
            return;
        }
        if self.document().kind() == DocumentKind::Tex {
            self.begin_new_tex_table(context);
            return;
        }
        if !self.document().kind().is_typst() {
            return;
        }
        let cursor = self.editor_snapshot(context).cursor.primary.index.0;
        let Some(prefix) =
            crate::editor_features::table_insertion_prefix(self.document().source(), cursor)
        else {
            self.notice = Some(Notice {
                message: "Place the cursor in markup or between code expressions to insert a table"
                    .into(),
                kind: NoticeKind::Info,
            });
            return;
        };
        let mut table = editable_table_at("#table(columns: 2, [], [], [], [])", 2).unwrap();
        table.source_range = cursor..cursor;
        self.begin_table_editor(table);
        if let Some(TableEditorDialog::Typst(dialog)) = &mut self.table_editor {
            dialog.insertion_prefix = Some(prefix);
        }
    }

    fn begin_rename(&mut self, path: PathBuf) {
        if self.document_flow_busy() || self.local_save.is_running() || self.process_close_pending()
        {
            return;
        }
        if self.is_overleaf_path(&path) {
            self.begin_overleaf_file_action(overleaf::files::Action::Rename(path));
            return;
        }
        let Some(name) = path.file_name() else {
            return;
        };
        self.rename_dialog = Some(RenameDialog {
            name: name.to_string_lossy().into_owned(),
            path,
            focus: true,
            create: false,
            error: None,
            edit_events: Vec::new(),
        });
        self.rename_overlay_focus = ModalFocus::default();
    }

    fn commit_rename(&mut self, old_path: PathBuf, name: String, context: &egui::Context) {
        // The admitted save owns an immutable source/path pair. Explorer and
        // deferred dialog actions must observe the same exclusion as File > Rename.
        if self.document_workflow.save_in_flight()
            || self.local_save.is_running()
            || self.workspace_switch.active()
            || self.process_close_pending()
        {
            self.notice = Some(Notice {
                message: "Finish the current file operation before renaming.".into(),
                kind: NoticeKind::Info,
            });
            return;
        }
        if self.is_overleaf_path(&old_path) {
            self.begin_overleaf_file_action(overleaf::files::Action::Rename(old_path));
            return;
        }
        let name = name.trim();
        if let Err(error) = crate::workspace::validate_entry_name(name.as_ref()) {
            self.begin_rename(old_path);
            if let Some(dialog) = &mut self.rename_dialog {
                dialog.name = name.into();
                dialog.error = Some(error.to_string());
            }
            return;
        }
        let Some(parent) = old_path.parent() else {
            return;
        };
        let new_path = parent.join(name);
        if old_path == new_path {
            return;
        }
        let renames_current_document = self
            .document()
            .path()
            .as_ref()
            .is_some_and(|current| same_path(current, &old_path));
        let renames_preview_document = self
            .designated_preview_path()
            .is_some_and(|preview| same_path(&preview, &old_path));
        let preserve_designated_preview = renames_current_document
            && !renames_preview_document
            && self.should_keep_designated_preview(&new_path);
        let reload_binary_document =
            renames_current_document && self.document().kind().preview_only();
        let renamed_kind =
            crate::document::detect_document(&new_path, self.document().source().as_bytes())
                .ok()
                .filter(|kind| kind.is_editable())
                .unwrap_or(DocumentKind::Text);
        if renames_current_document && let Err(error) = self.document().can_rename(renamed_kind) {
            self.show_file_error(error.to_string());
            return;
        }
        if let Err(error) = self.preflight_parked_rename(&old_path, &new_path) {
            self.begin_rename(old_path);
            if let Some(dialog) = &mut self.rename_dialog {
                dialog.name = name.into();
                dialog.error = Some(error);
            }
            return;
        }
        if let Err(error) = crate::workspace::WorkspaceRoot::open(parent)
            .and_then(|root| root.rename(&old_path, name.as_ref()))
        {
            self.begin_rename(old_path);
            if let Some(dialog) = &mut self.rename_dialog {
                dialog.name = name.into();
                dialog.error = Some(if error.kind() == std::io::ErrorKind::AlreadyExists {
                    format!("{name} already exists")
                } else {
                    error.to_string()
                });
            }
            return;
        }
        let new_path = new_path.canonicalize().unwrap_or(new_path);
        if new_path.is_dir() {
            self.relocate_folder(&old_path, &new_path, context);
            return;
        }
        self.rename_parked_tab(&old_path, &new_path);
        if reload_binary_document {
            // Reload from the renamed file so detection sees the real binary
            // bytes. Using `self.document().source()` here would pass an empty buffer for
            // PDFs/images and could incorrectly turn them into editable text.
            self.load_path(new_path.clone());
        } else if renames_current_document {
            self.document_mut()
                .rename(new_path.clone(), renamed_kind)
                .expect("rename preflight above");
            self.remember_open_document(&new_path);
            if preserve_designated_preview {
                self.reopen_tinymist_current_document(&new_path, self.document().kind());
                self.refresh_workspace();
            } else {
                self.reset_document_services();
            }
            if self.document().kind().typesetting_language().is_some() {
                self.schedule_compile_now();
            } else {
                self.preview.status = PreviewStatus::Ready(Duration::ZERO);
            }
        }
        self.refresh_workspace();
        if renames_preview_document && !renames_current_document {
            // Renaming the current document already reset its services above.
            self.restart_tinymist();
            self.schedule_compile_now();
            self.rebuild_project_index(context);
        }
        let name = new_path
            .file_name()
            .unwrap_or(new_path.as_os_str())
            .to_string_lossy();
        self.report_action(NoticeKind::Success, format!("Renamed file to {name}"));
    }

    fn convert_math_from_menu(
        &mut self,
        target: crate::math_conversion::Target,
        choice: &str,
        context: &egui::Context,
    ) {
        if self.reject_read_only_edit(context) {
            return;
        }
        if target.document_key != Some(self.document().key())
            || self.document().source().get(target.range.clone()) != Some(target.original.as_str())
        {
            self.show_file_error("The formula changed; reopen its menu before converting".into());
        } else if let Some(replacement) = target.replacement(choice) {
            let cursor = self.editor_snapshot(context).cursor;
            let caret = self.document().source()[..target.range.start]
                .chars()
                .count()
                + replacement.chars().count();
            let edit = if self.document().kind() == DocumentKind::Tex {
                crate::tex::imports::prepare_edit(
                    self.document().source(),
                    target.range.clone(),
                    &replacement,
                    caret,
                    &crate::tex::imports::Requirements::fragment(&replacement),
                )
            } else {
                Ok(crate::tex::imports::PreparedEdit {
                    byte_range: target.range.clone(),
                    replacement,
                    cursor: caret,
                    added: vec![],
                })
            };
            let edit = match edit {
                Ok(edit) => edit,
                Err(error) => {
                    self.show_file_error(error);
                    return;
                }
            };
            let format = if choice.starts_with("Inline math") {
                "inline math".to_owned()
            } else if choice.starts_with("Display math") {
                "display math".to_owned()
            } else {
                format!("the {choice} environment")
            };
            if self.document().source().get(edit.byte_range.clone())
                == Some(edit.replacement.as_str())
            {
                self.report_action(NoticeKind::Info, format!("Formula is already in {format}"));
                return;
            }
            let mut message = format!("Converted to {format}");
            if target.moves_punctuation_inside() {
                message.push_str(" and moved punctuation inside");
            }
            self.document_mut().edit(cursor, |source| {
                source.replace_range(edit.byte_range, &edit.replacement)
            });
            self.pending_editor_selection = Some(EditorSelection::Focus(edit.cursor..edit.cursor));
            self.find_bar.search.clear();
            self.mark_edited();
            self.queue_math_conversion_format(context);
            self.report_action(NoticeKind::Success, message);
        }
    }

    fn execute_pending_app_popup_action(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let Some(action) = self.pending_app_popup_action.take() else {
            return;
        };
        let action = match action {
            AppPopupAction::PaletteQuit => {
                crate::windowing::queue_process_quit(context);
                return;
            }
            AppPopupAction::PaletteWorkspace { origin, command } => {
                let Some(action) = origin.execute(self, command, context) else {
                    return;
                };
                crate::window_host::return_focus(context);
                AppPopupAction::Workspace(action)
            }
            AppPopupAction::PaletteEditor {
                tab,
                document,
                action,
            } => {
                if !self.palette_source_owner_current(tab, document) {
                    return;
                }
                if matches!(
                    action,
                    EditorMenuAction::OpenLink(_) | EditorMenuAction::ConvertMath(..)
                ) {
                    crate::window_host::return_focus(context);
                }
                AppPopupAction::Editor(action)
            }
            action => action,
        };
        match action {
            AppPopupAction::PaletteQuit
            | AppPopupAction::PaletteWorkspace { .. }
            | AppPopupAction::PaletteEditor { .. } => unreachable!(),
            #[cfg(any(target_os = "macos", target_os = "windows", test))]
            AppPopupAction::RevealPreviewSource(target) => self.reveal_web_preview_source(target),
            AppPopupAction::Palette { action, origin } => {
                self.execute_palette_action(action, origin, context, frame)
            }
            AppPopupAction::PaletteView { view, origin } => {
                self.execute_palette_view(view, origin, context)
            }
            AppPopupAction::PaletteAutofix {
                tab,
                document,
                rule,
            } => {
                self.execute_palette_autofix(tab, document, rule, context);
            }

            AppPopupAction::TexQuickFix { panel, action } => {
                self.run_tex_quick_fix(panel, action, context);
            }
            AppPopupAction::Command(command) => {
                let viewport = focused_input_viewport(context);
                if !self.route_edit_command_to_focused_widget(command, context, viewport) {
                    self.execute_app_command(command, context, frame);
                }
            }
            AppPopupAction::Editor(EditorMenuAction::Command(command)) => {
                self.execute_app_command(command, context, frame)
            }
            AppPopupAction::Editor(EditorMenuAction::RevealInPreview(source)) => {
                self.execute_source_menu_jump(source);
            }
            AppPopupAction::Editor(EditorMenuAction::OpenLink(target)) => {
                self.follow_preview_link(&target)
            }
            AppPopupAction::Editor(EditorMenuAction::ConvertMath(target, choice)) => {
                self.convert_math_from_menu(target, &choice, context);
            }
            AppPopupAction::Editor(EditorMenuAction::SuggestFix(target)) => {
                self.begin_diagnostic_fix(*target, context);
            }
            AppPopupAction::Editor(EditorMenuAction::Refactor(target, operation)) => {
                self.begin_tex_refactor(target, operation, context);
            }
            AppPopupAction::Editor(EditorMenuAction::Liquid(target)) => {
                self.begin_liquid_check(target, context);
            }
            AppPopupAction::Editor(EditorMenuAction::EditTable(table)) => {
                if self.reject_read_only_edit(context) {
                    return;
                }
                if table.key != self.document().key() {
                    self.show_file_error(
                        "The table changed; reopen its menu before editing".into(),
                    );
                } else {
                    self.begin_table_target(*table.target);
                }
            }
            AppPopupAction::Workspace(action) => match action {
                WorkspaceMenuAction::Overleaf(action) => self.begin_overleaf_file_action(action),
                WorkspaceMenuAction::Open(path) => {
                    if !self.open_overleaf_path(&path)
                        && self
                            .document()
                            .path()
                            .as_ref()
                            .is_none_or(|current| !same_path(current, &path))
                    {
                        self.request_document_replacement(
                            DeferredDocumentAction::LoadPath(path),
                            "opening another project file",
                        );
                    }
                }
                WorkspaceMenuAction::OpenInNewWindow(path) => {
                    self.pending_window_requests
                        .push_back(EditorWindowRequest::Open(path));
                }
                WorkspaceMenuAction::TogglePreview(path) => {
                    self.toggle_file_for_preview(path, context)
                }
                WorkspaceMenuAction::Rename(path) => self.begin_rename(path),
                WorkspaceMenuAction::NewFile { directory, tex } => {
                    self.begin_workspace_new_file(directory, tex);
                }
                WorkspaceMenuAction::Duplicate(path) => {
                    self.duplicate_workspace_entry(path, context);
                }
                WorkspaceMenuAction::Delete(path) => {
                    if self.is_overleaf_path(&path) {
                        self.begin_overleaf_file_action(overleaf::files::Action::Delete(path));
                    } else if !self.document_flow_busy() {
                        self.document_workflow.set_modal(AppModal::DeleteFile {
                            message: format!(
                                "Permanently delete {}? This cannot be undone. Any unsaved edits to this file will also be discarded.",
                                path.display()
                            ),
                            path,
                        });
                        self.set_active_autosave_deadline(None);
                    }
                }
                WorkspaceMenuAction::Copy { path, kind } => {
                    if let Some(text) = workspace_copy_text(&path, &self.project_root(), kind) {
                        context.copy_text(text);
                    } else {
                        self.notice = Some(Notice {
                            message: format!(
                                "Could not copy the {} for {}",
                                workspace_copy_kind_description(kind),
                                path.display()
                            ),
                            kind: NoticeKind::Error,
                        });
                    }
                }
                WorkspaceMenuAction::Reveal(path) => {
                    if let Err(error) = reveal_in_file_manager(&path) {
                        self.notice = Some(Notice {
                            message: error,
                            kind: NoticeKind::Error,
                        });
                    }
                }
            },

            AppPopupAction::SetDocumentFont { target, family } => {
                self.replace_document_font(target, &family, context);
            }
        }
    }

    fn replace_document_font(
        &mut self,
        target: FontArgumentTarget,
        family: &str,
        context: &egui::Context,
    ) {
        if self.reject_read_only_edit(context) {
            return;
        }
        if target.value_range.end > self.document().source().len()
            || !self
                .document()
                .source()
                .is_char_boundary(target.value_range.start)
            || !self
                .document()
                .source()
                .is_char_boundary(target.value_range.end)
        {
            self.notice = Some(Notice {
                message: "The font argument changed before it could be updated".to_owned(),
                kind: NoticeKind::Info,
            });
            return;
        }
        let snapshot = self.editor_snapshot(context);
        let replacement = family.replace('\\', "\\\\").replace('"', "\\\"");
        let selection_end = self.document().source()[..target.value_range.start]
            .chars()
            .count()
            + replacement.chars().count();
        self.document_mut().edit(snapshot.cursor, |source| {
            source.replace_range(target.value_range, &replacement)
        });
        self.pending_editor_selection = Some(EditorSelection::Focus(selection_end..selection_end));
        self.find_bar.search.clear();
        self.mark_edited();
        self.notice = Some(Notice {
            message: format!("Set document font to {family}"),
            kind: NoticeKind::Success,
        });
    }

    fn compiler_service_state(&self) -> ServiceState {
        if !self.source_preview_available() {
            return ServiceState::Disabled("The selected file has no PDF build engine".to_owned());
        }
        if !self.may_run_compilation() {
            return ServiceState::Disabled("Automatic preview updates are paused".to_owned());
        }
        match self.preview.status {
            PreviewStatus::Waiting => ServiceState::Starting("Document build queued".to_owned()),
            PreviewStatus::Compiling => ServiceState::Starting("Building the document".to_owned()),
            PreviewStatus::Ready(_) => ServiceState::Ready("Preview ready".to_owned()),
            PreviewStatus::Error => {
                let detail = self
                    .preview
                    .raw_diagnostics
                    .lines()
                    .find(|line| !line.trim().is_empty())
                    .unwrap_or("The current document did not build")
                    .to_owned();
                if detail.contains("Could not start Typst")
                    || detail.contains("watch` stopped unexpectedly")
                {
                    ServiceState::Failed(detail)
                } else {
                    ServiceState::Degraded(detail)
                }
            }
        }
    }

    fn pdf_renderer_service_state(&self) -> ServiceState {
        if self.pdfium_asset_requested() {
            self.pdfium_asset.service_state()
        } else if self.pdfium_preview_requested() {
            self.pdfium_preview.service_state()
        } else {
            ServiceState::Disabled("Tinymist renders the selected Typst preview".into())
        }
    }

    fn show_workspace(&mut self, ui: &mut egui::Ui) -> Option<f32> {
        let _span = crate::performance::span("ui.explorer");
        let remote = self.overleaf_explorer().map(|(workspace, name, status)| {
            (
                workspace.clone(),
                format!("Overleaf · {name}"),
                status.text.to_owned(),
                status.tone,
            )
        });
        let workspace = remote
            .as_ref()
            .map(|(workspace, ..)| workspace)
            .or(self.workspace.as_ref());
        let explorer_root = remote
            .as_ref()
            .map(|(workspace, ..)| workspace.root().to_owned())
            .unwrap_or_else(|| self.workspace_root.clone());
        let read_only = remote.is_some() && !self.overleaf_persistent_path(&explorer_root);
        let fallback_label;
        let label = if self.snapshot_scene.is_some() {
            "Theme gallery workspace"
        } else if let Some((_, label, ..)) = &remote {
            label.as_str()
        } else {
            fallback_label = self.overleaf_workspace_label().unwrap_or_else(|| {
                self.workspace
                    .as_ref()
                    .map(|workspace| workspace.root().display().to_string())
                    .unwrap_or_else(|| self.project_root().display().to_string())
            });
            &fallback_label
        };
        let preview = self.designated_preview_path();
        let dirty = self.tabs.has_unsaved_changes();
        let output =
            explorer_view::show(
                ui,
                explorer_view::Input {
                    root: &explorer_root,
                    label,
                    status: remote.as_ref().map(|(_, _, text, tone)| {
                        explorer_view::WorkspaceStatus { text, tone: *tone }
                    }),
                    snapshot: workspace.map(WorkspaceTree::shared_snapshot),
                    read_only,
                    index: &self.project_index,
                    tex_labels: self.preview.compiled_tex_labels(),
                    history: self.document().kind().is_editable().then_some(
                        explorer_view::History {
                            document: &self.tabs.current_record().document,
                            comparison: self
                                .history_diff
                                .as_ref()
                                .map(history_diff::Review::selection),
                        },
                    ),
                    project_kind: self.preview_document_kind(),
                    active: self.tabs.current_record().document.path().as_deref(),
                    preview: preview.as_deref(),
                    statuses: &self.git_editor.statuses,
                    error: self.workspace_error.as_deref(),
                    order: self.settings.explorer_order,
                    git_visible: self.git.visible,
                    handwriting: self.settings.handwriting,
                    tex: self.document().kind() == DocumentKind::Tex
                        || self.document().config().is_some(),
                },
                &mut self.explorer,
                &mut self.symbol_drawing,
                |ui| {
                    self.git.show(
                        ui,
                        dirty,
                        self.settings.git_diff_style,
                        self.settings.toolbar_style,
                    )
                },
            );
        if let Some(symbol) = output.insert_symbol {
            self.insert_generated_symbol(ui.ctx(), &symbol);
        }
        if let Some((key, index)) = output.history_target {
            self.close_history_diff(ui.ctx());
            self.jump_editor_history(ui.ctx(), key, index);
        }
        if let Some(selection) = output.history_diff {
            self.open_history_diff(ui.ctx(), selection);
        }
        if output.change_root {
            if remote.is_some() {
                self.begin_overleaf(ui.ctx());
            } else {
                self.open_workspace_chooser();
            }
        }
        if output.refresh {
            if remote.is_some() {
                self.refresh_overleaf();
            } else {
                self.refresh_workspace();
            }
        }
        if output.repaint {
            ui.ctx().request_repaint();
        }
        if let Some(mut git) = output.git {
            self.git
                .set_configuration_pending(self.git_setup.applying());
            self.git
                .set_local_copy_pending(self.overleaf_local_copy_pending());
            let configure = git.setup;
            let open_file_diff = git.open_file_diff.take();
            self.git.apply_view_output(ui.ctx(), git);
            if configure {
                self.begin_git_setup(ui.ctx());
            }
            if let Some(path) = open_file_diff {
                self.request_git_file_diff(ui.ctx(), path);
            }
            if let Some(request) = self.git.take_revert_request() {
                self.document_workflow.set_modal(AppModal::RevertGit {
                    message: request.message(),
                    request,
                });
            }
        }
        if output.packages {
            self.open_package_manager(ui.ctx());
        }
        if let Some(query) = output.tex_documentation {
            self.begin_tex_documentation((!query.is_empty()).then_some(query), ui.ctx());
        }
        if let Some(path) = output.open
            && !self.open_overleaf_path(&path)
            && self
                .document()
                .path()
                .as_ref()
                .is_none_or(|current| !same_path(current, &path))
        {
            self.request_document_replacement(
                DeferredDocumentAction::LoadPath(path),
                "opening another project file",
            );
        }
        if let Some((path, line)) = output.index_target {
            self.navigate_file_location(
                path,
                None,
                Some((line, 1)),
                "opening a project index entry",
            );
        }
        if let Some(menu) = output.context_menu {
            self.open_app_popup(AppPopup::Workspace {
                anchor: menu.anchor,
                path: menu.path,
                is_file: menu.is_file,
            });
        }
        output.comparison_bottom
    }

    fn clear_editor_hover(&mut self) {
        // Clearing the request state is the single invalidation path for a
        // semantic hover. Tinymist replies still carry the old request token,
        // so the event adapter cannot revive a dismissed or replaced target.
        self.editor_hover = None;
    }

    fn refresh_diagnostic_tooltip(&mut self, context: &egui::Context) {
        if self.diagnostic_tooltip.is_none() {
            return;
        }
        self.prepare_diagnostic_visibility(None);
        let Some(tooltip) = self.diagnostic_tooltip.as_ref() else {
            return;
        };
        let source = self.diagnostic_presentation();
        if tooltip.source == source {
            return;
        }
        let same_document = tooltip.source.0 == source.0;
        self.prepare_editor_data();
        let tooltip = self.diagnostic_tooltip.as_mut().unwrap();
        if same_document
            && self
                .editor_data
                .line_diagnostics()
                .iter()
                .any(|diagnostic| {
                    diagnostic.line == tooltip.line
                        && diagnostic.severity == tooltip.severity
                        && diagnostic.detail == tooltip.detail
                })
        {
            tooltip.source = source;
            return;
        }
        // Native pointer handoff retains a payload, not the diagnostic that
        // produced it. Invalidate both when that source is edited or resolved.
        self.diagnostic_tooltip = None;
        let geometry = tooltip_geometry_id(context);
        let interaction = tooltip_interaction_id(context);
        let timing = diagnostic_hover_timing_id(context);
        context.data_mut(|data| {
            data.remove::<TooltipGeometry>(geometry);
            data.remove::<TooltipInteractionState>(interaction);
        });
        reset_hover_timing(context, timing);
    }

    fn dismiss_hover_on_scroll(&mut self, context: &egui::Context) {
        self.tooltip_request = None;
        self.clear_editor_hover();
        self.diagnostic_tooltip = None;
        self.clear_asset_hover();
        clear_native_hover_overlay(context);
        clear_asset_hover_candidate(context);
        let geometry_id = tooltip_geometry_id(context);
        let interaction_id = tooltip_interaction_id(context);
        context.data_mut(|data| {
            data.remove::<TooltipGeometry>(geometry_id);
            data.remove::<TooltipInteractionState>(interaction_id);
        });
    }

    fn dismiss_keyboard_tooltip(&mut self, context: &egui::Context) {
        self.tooltip_request = None;
        self.clear_editor_hover();
        self.diagnostic_tooltip = None;
        self.clear_asset_hover();
        clear_native_hover_overlay(context);
        let id = tooltip_interaction_id(context);
        let geometry_id = tooltip_geometry_id(context);
        let dismissed_id = viewport_scoped_id(context, "dismissed-tooltip-origin");
        context.data_mut(|data| {
            if let Some(geometry) = data.get_temp::<TooltipGeometry>(geometry_id) {
                data.insert_temp(dismissed_id, geometry.origin);
            }
            if let Some(mut state) = data.get_temp::<TooltipInteractionState>(id) {
                state.dismiss();
                data.insert_temp(id, state);
            }
        });
        crate::window_host::focus(
            context,
            context.viewport_id(),
            crate::window_host::FocusCause::UserAction,
        );
    }

    fn focus_requested_tooltip(&mut self, context: &egui::Context) {
        if self.tooltip_request.is_none() {
            return;
        }
        let overlay_id = native_hover_tooltip_id(context);
        let identity = self
            .asset_hover
            .as_ref()
            .map(|hover| asset_tooltip_identity(hover.origin, &hover.path))
            .or_else(|| {
                self.diagnostic_tooltip
                    .as_ref()
                    .map(|tooltip| tooltip_identity(tooltip.origin, &tooltip.detail))
            })
            .or_else(|| {
                context.data(|data| {
                    data.get_temp::<HoverTooltipOverlay>(overlay_id)
                        .map(|tooltip| tooltip_identity(tooltip.origin, &tooltip.detail))
                })
            });
        if let Some(identity) = identity {
            let mut state = TooltipInteractionState::new(identity);
            state.request_focus();
            let id = tooltip_interaction_id(context);
            context.data_mut(|data| data.insert_temp(id, state));
            self.tooltip_request = None;
        }
    }

    fn update_editor_hover(&mut self, ui: &mut egui::Ui, hovered: Option<(Range<usize>, Rect)>) {
        let timing_id = native_hover_tooltip_id(ui.ctx()).with("semantic-hover-timing");
        let Some((range, rect)) = hovered else {
            self.clear_editor_hover();
            reset_hover_timing(ui.ctx(), timing_id);
            return;
        };
        // A different hover target may lie under the pointer while it travels
        // toward an already visible native tooltip. Do not let that target
        // replace the active payload during the handoff.
        if native_tooltip_handoff_blocks(ui.ctx(), rect.expand(theme::SPACE.tight)) {
            return;
        }
        let (generation, uri) = self.editor_lsp_identity();
        let (Some(generation), Some(uri)) = (generation, uri.map(str::to_owned)) else {
            self.clear_editor_hover();
            return;
        };
        let version = revision_as_i32(self.document().revision());
        let changed = self.editor_hover.as_ref().is_none_or(|hover| {
            hover.range != range || hover.uri != uri || hover.version != version
        });
        if changed {
            let request_token = self.next_editor_hover_token;
            self.next_editor_hover_token = self.next_editor_hover_token.wrapping_add(1).max(1);
            self.editor_hover = Some(EditorHoverState {
                key: self.document().key(),
                range: range.clone(),
                request_token,
                uri: uri.clone(),
                version,
                phase: HoverPhase::Unrequested,
            });
        }

        let response = ui.interact(
            rect.expand(theme::SPACE.tight),
            source_editor_id(ui.ctx()).with(("semantic-hover", range.start, range.end)),
            Sense::hover(),
        );
        let opacity = if self.tooltip_request.is_some() {
            Some(1.0)
        } else {
            hover_opacity(&response, timing_id)
        };

        let should_request = hover_request_ready(
            opacity.is_some(),
            self.editor_lsp_ready(),
            self.editor_lsp_ready(),
            self.editor_hover
                .as_ref()
                .is_none_or(|hover| !matches!(hover.phase, HoverPhase::Unrequested)),
        );
        if should_request {
            let position = if self.document().config().is_none() {
                Some(lsp_position_at_scalar(
                    self.document().source(),
                    ScalarOffset::new(range.start),
                ))
            } else {
                self.document()
                    .canonical_snapshot()
                    .ok()
                    .and_then(|snapshot| {
                        snapshot.canonical_lsp_position(ScalarOffset::new(range.start))
                    })
            };
            let Some(position) = position else {
                return;
            };
            let is_tex = self.document().kind() == DocumentKind::Tex;
            if let Some(hover) = &mut self.editor_hover {
                hover.phase = HoverPhase::Pending;
                let result = if is_tex {
                    self.tex_service.request(crate::tex::RequestKind::Hover {
                        position,
                        token: hover.request_token,
                    })
                } else {
                    self.tinymist
                        .hover_document(generation, uri, version, position, hover.request_token)
                        .map_err(|error| error.to_string())
                };
                match result {
                    Ok(()) => {
                        self.activity.hover = Some(hover.request_token);
                        self.activity.intelligence_error = None;
                    }
                    Err(error) => {
                        hover.phase = HoverPhase::Unavailable;
                        self.activity.intelligence_error = Some(error);
                    }
                }
            }
        }

        if let (Some(opacity), Some(detail)) = (
            opacity,
            self.editor_hover
                .as_ref()
                .and_then(EditorHoverState::detail),
        ) {
            let tooltip_id = native_hover_tooltip_id(ui.ctx());
            let origin = rect.expand(theme::SPACE.tight);
            let kind = if self.document().kind() == DocumentKind::Tex {
                tooltips::tex_hover_kind(detail)
            } else {
                tooltips::TooltipKind::Markdown
            };
            let tooltip = HoverTooltipOverlay {
                origin,
                anchor: tooltips::semantic_hover_anchor(origin, kind),
                detail: detail.clone(),
                opacity,
                kind,
            };
            // Semantic hover results use the same native viewport as toolbar
            // and diagnostic tooltips. Route them through the same handoff
            // gate so an editor token crossed en route cannot replace the
            // tooltip the pointer is approaching.
            if !native_tooltip_handoff_blocks(ui.ctx(), tooltip.origin) {
                ui.ctx()
                    .data_mut(|data| data.insert_temp(tooltip_id, tooltip));
            }
        }
    }

    fn install_local_completion(
        &mut self,
        cursor: usize,
        anchor: Rect,
        explicit: bool,
        all_items: Vec<CompletionItem>,
    ) -> bool {
        let items =
            crate::completion::filtered_for_source(&all_items, self.document().source(), cursor);
        if items.is_empty() {
            self.editor_completion = None;
            return false;
        }
        self.editor_completion = Some(EditorCompletionState {
            key: self.document().key(),
            provenance: CompletionProvenance::Local,
            version: revision_as_i32(self.document().revision()),
            cursor,
            source_cursor: cursor,
            anchor,
            explicit,
            is_incomplete: false,
            selected: 0,
            items,
            all_items,
            source: self.document().source().clone(),
        });
        true
    }

    fn request_editor_completion(&mut self, cursor: usize, anchor: Rect, explicit: bool) {
        if self.source_edit_blocked() {
            return;
        }
        self.prepare_editor_source_data();
        let kind = self.document().kind();
        let (snippet_kind, snippet_context) =
            self.editor_data.snippet_language_context(cursor, kind);
        let snippet_items = crate::snippets::items_from(
            &self.settings.snippet_presets,
            &self.settings.snippets,
            snippet_kind,
            self.document().source(),
            cursor,
            snippet_context,
        )
        .unwrap_or_default();
        // Embedded TeX and font arguments have dedicated local providers.
        // Snippets add candidates; they never claim the language server's region.
        let built_in = kind
            .is_typst()
            .then(|| {
                self.editor_data.tex_completions(cursor).or_else(|| {
                    crate::completion::font_items(
                        self.document().source(),
                        cursor,
                        &self.font_catalog,
                    )
                })
            })
            .flatten();
        if let Some(mut all_items) = built_in {
            all_items.extend(snippet_items);
            self.install_local_completion(cursor, anchor, explicit, all_items);
            return;
        }
        if !explicit
            && self.document().source()[self.editor_data.char_to_byte(cursor.saturating_sub(1))..]
                .starts_with(|c: char| c.is_whitespace() || c == '"')
        {
            self.editor_completion = None;
            return;
        }
        let ready = self.editor_lsp_ready();
        let (generation, uri) = self.editor_lsp_identity();
        let (Some(generation), Some(uri)) = (generation, uri.map(str::to_owned)) else {
            let local =
                self.install_local_completion(cursor, anchor, explicit, snippet_items.clone());
            if explicit && !local {
                self.notice = Some(Notice {
                    message: "Completions are unavailable until the language server is ready"
                        .to_owned(),
                    kind: NoticeKind::Info,
                });
            }
            return;
        };
        if !ready {
            let local =
                self.install_local_completion(cursor, anchor, explicit, snippet_items.clone());
            if explicit && !local {
                self.notice = Some(Notice {
                    message: "Completions are unavailable until the language server is ready"
                        .to_owned(),
                    kind: NoticeKind::Info,
                });
            }
            return;
        }

        let cursor = cursor.min(self.editor_data.source_metrics().char_count);
        let version = revision_as_i32(self.document().revision());
        let request_token = self.next_editor_completion_token;
        self.next_editor_completion_token =
            self.next_editor_completion_token.wrapping_add(1).max(1);
        let (position, source_cursor, source) = if self.document().config().is_none() {
            (
                self.editor_data.lsp_position_at_char(cursor),
                cursor,
                self.document().source().clone(),
            )
        } else {
            let snapshot = match self.document().canonical_snapshot() {
                Ok(snapshot) => snapshot,
                Err(error) => {
                    let local = self.install_local_completion(
                        cursor,
                        anchor,
                        explicit,
                        snippet_items.clone(),
                    );
                    if explicit && !local {
                        self.notice = Some(Notice {
                            message: error.to_string(),
                            kind: NoticeKind::Info,
                        });
                    }
                    return;
                }
            };
            let Some(position) = snapshot.canonical_lsp_position(ScalarOffset::new(cursor)) else {
                self.install_local_completion(cursor, anchor, explicit, snippet_items);
                return;
            };
            let Some(source_cursor) = snapshot.canonical_scalar_cursor(ScalarOffset::new(cursor))
            else {
                self.install_local_completion(cursor, anchor, explicit, snippet_items);
                return;
            };
            (position, source_cursor.get(), snapshot.source().to_owned())
        };
        let result = if self.document().kind() == DocumentKind::Tex {
            self.tex_service
                .request(crate::tex::RequestKind::Completion {
                    position,
                    token: request_token,
                })
        } else {
            self.tinymist
                .complete_document(generation, uri.clone(), version, position, request_token)
                .map_err(|e| e.to_string())
        };
        match result {
            Ok(()) => {
                self.activity.completion = Some(request_token);
                self.activity.intelligence_error = None;
                // A safely rebased batch can stay visible while the new server
                // request runs. Never carry edits from an older source/revision.
                let cached: Vec<_> = self
                    .editor_completion
                    .as_ref()
                    .filter(|state| {
                        state.key == self.document().key()
                            && state
                                .provenance
                                .is_current(Some(generation), Some(uri.as_str()))
                            && state.cursor == cursor
                            && state.version == version
                            && state.source == source
                            && state.source_cursor == source_cursor
                    })
                    .map(|state| {
                        state
                            .all_items
                            .iter()
                            .filter(|item| {
                                item.origin
                                    == crate::lsp::protocol::CompletionOrigin::LanguageServer
                            })
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();
                let mut visible = crate::completion::filtered(
                    &snippet_items,
                    &crate::completion::query(self.document().source(), cursor),
                );
                visible.extend(crate::completion::filtered_for_source(
                    &cached,
                    &source,
                    source_cursor,
                ));
                let mut all_items = snippet_items;
                all_items.extend(cached);
                self.editor_completion = Some(EditorCompletionState {
                    key: self.document().key(),
                    provenance: CompletionProvenance::Server {
                        generation,
                        uri,
                        request_token,
                    },
                    version,
                    cursor,
                    source_cursor,
                    anchor,
                    explicit,
                    is_incomplete: false,
                    selected: 0,
                    items: visible,
                    all_items,
                    source,
                });
            }
            Err(error) => {
                self.activity.intelligence_error = Some(error.clone());
                let local = self.install_local_completion(cursor, anchor, explicit, snippet_items);
                if explicit && !local {
                    self.notice = Some(Notice {
                        message: format!("Could not request completions: {error}"),
                        kind: NoticeKind::Error,
                    });
                }
            }
        }
    }

    fn receive_editor_completions(
        &mut self,
        response: EditorCompletionResponse,
        context: &egui::Context,
    ) {
        let EditorCompletionResponse {
            generation,
            uri,
            version,
            request_token,
            is_incomplete,
            mut items,
        } = response;
        if self.activity.completion == Some(request_token) {
            self.activity.completion = None;
        }
        let document_revision = self.document().revision();
        let document_key = self.document().key();
        let request_key = self
            .editor_completion
            .as_ref()
            .map_or(document_key, |completion| completion.key);
        let sync_current = self.editor_accepts_reply(
            crate::tinymist_sync::ReplyIdentity {
                generation,
                uri: &uri,
                version,
                key: request_key,
            },
            document_key,
        );
        let (active_generation, active_uri) = self.editor_lsp_identity();
        let active_uri = active_uri.map(str::to_owned);
        let display_source = self.document().source().clone();
        let Some(completion) = &mut self.editor_completion else {
            return;
        };
        let current = sync_current
            && completion_response_matches(
                completion,
                generation,
                &uri,
                version,
                request_token,
                active_generation,
                active_uri.as_deref(),
                revision_as_i32(document_revision),
            );
        if !current || completion.key != document_key {
            return;
        }
        items.retain(|item| !item.label.trim().is_empty());
        items.sort_by(|left, right| {
            left.sort_text
                .as_deref()
                .unwrap_or(&left.label)
                .cmp(right.sort_text.as_deref().unwrap_or(&right.label))
                .then_with(|| left.label.cmp(&right.label))
        });
        let mut all_items = items;
        let mut items = crate::completion::filtered_for_source(
            &all_items,
            &completion.source,
            completion.source_cursor,
        );
        let snippets: Vec<_> = completion
            .all_items
            .iter()
            .filter(|item| item.origin == crate::lsp::protocol::CompletionOrigin::Snippet)
            .cloned()
            .collect();
        let mut local = crate::completion::filtered(
            &snippets,
            &crate::completion::query(&display_source, completion.cursor),
        );
        local.append(&mut items);
        let items = local;
        all_items.extend(snippets);
        if items.is_empty() {
            self.editor_completion = None;
            return;
        }
        completion.is_incomplete = is_incomplete;
        completion.selected = 0;
        completion.items = items;
        completion.all_items = all_items;
        context.request_repaint();
    }

    fn apply_editor_completion(&mut self, index: usize, context: &egui::Context) {
        if self.reject_read_only_edit(context) {
            return;
        }
        let Some(completion) = self.editor_completion.as_ref() else {
            return;
        };
        let (generation, uri) = self.editor_lsp_identity();
        let current = completion.provenance.is_current(generation, uri)
            && completion.version == revision_as_i32(self.document().revision());
        if !current || completion.key != self.document().key() {
            self.editor_completion = None;
            return;
        }
        let Some(item) = completion.items.get(index).cloned() else {
            return;
        };
        let local = completion.provenance.is_local()
            || item.origin == crate::lsp::protocol::CompletionOrigin::Snippet;
        let coordinates = if local {
            crate::completion_edit::CompletionCoordinates::Display
        } else {
            crate::completion_edit::CompletionCoordinates::Canonical
        };
        let transaction = crate::completion_edit::CompletionTransaction::prepare(
            completion.key,
            if local {
                self.document().source()
            } else {
                &completion.source
            },
            if local {
                completion.cursor
            } else {
                completion.source_cursor
            },
            &item,
            coordinates,
        );
        let transaction = transaction.and_then(|mut transaction| {
            if self.document().kind() == DocumentKind::Tex {
                let text = item
                    .text_edit
                    .as_ref()
                    .map_or(item.insert_text.as_str(), |edit| edit.new_text.as_str());
                let text = if item.insert_text_is_snippet {
                    crate::completion_edit::expand_lsp_snippet(text)?.text
                } else {
                    text.to_owned()
                };
                transaction.add_tex_imports(&crate::tex::imports::Requirements::fragment(&text))?;
            }
            Ok(transaction)
        });
        let fields = transaction
            .as_ref()
            .ok()
            .map(|transaction| transaction.fields.clone())
            .unwrap_or_default();
        let snapshot = self.editor_snapshot(context);
        let selection = transaction
            .and_then(|transaction| transaction.commit(self.document_mut(), snapshot.cursor));
        let selection = match selection {
            Ok(selection) => selection,
            Err(error) => {
                self.editor_completion = None;
                self.notice = Some(Notice {
                    message: format!("Could not apply completion: {error}"),
                    kind: NoticeKind::Error,
                });
                return;
            }
        };
        self.snippet_session = if self.document().config().is_none() || local {
            crate::snippets::Session::new(self.document().key(), self.document().source(), fields)
        } else {
            None
        };
        let selection = self
            .snippet_session
            .as_ref()
            .map_or(selection, |session| session.selection());
        self.pending_editor_selection = Some(EditorSelection::Focus(selection));
        self.find_bar.search.clear();
        self.editor_completion = None;
        self.mark_edited();
        self.report_action(NoticeKind::Success, format!("Completed {}", item.label));
        let editor_id = source_editor_id(context);
        context.memory_mut(|memory| memory.request_focus(editor_id));
        context.request_repaint();
    }

    fn handle_editor_completion_keys(&mut self, context: &egui::Context) {
        // Enter at a block opener creates the body, even when automatic
        // language-name suggestions are visible. Tab still accepts them.
        if self.editor_completion.is_some()
            && self.settings.auto_pair_delimiters
            && self.document().kind().is_typst()
            && context.input(|input| {
                input.key_pressed(egui::Key::Enter) && input.modifiers == Modifiers::NONE
            })
            && let Some(range) =
                egui::text_edit::TextEditState::load(context, source_editor_id(context))
                    .and_then(|state| state.cursor.char_range())
            && range.primary.index == range.secondary.index
        {
            let source = self.tabs.current_record().document.source();
            let byte = source
                .char_indices()
                .nth(range.primary.index.0)
                .map_or(source.len(), |(byte, _)| byte);
            if self
                .auto_pair_syntax
                .newline(source, byte, self.settings.indent_spaces)
                .is_some()
            {
                self.editor_completion = None;
                return;
            }
        }
        let Some(completion) = &mut self.editor_completion else {
            return;
        };
        if context.input_mut(|input| input.consume_key(Modifiers::NONE, egui::Key::Escape)) {
            self.auto_pair_input.cancel();
            self.editor_completion = None;
            return;
        }
        if completion.items.is_empty() {
            return;
        }
        let len = completion.items.len();
        if context.input_mut(|input| input.consume_key(Modifiers::NONE, egui::Key::ArrowDown)) {
            self.auto_pair_input.cancel();
            completion.selected = (completion.selected + 1) % len;
            context.request_repaint();
        }
        if context.input_mut(|input| input.consume_key(Modifiers::NONE, egui::Key::ArrowUp)) {
            self.auto_pair_input.cancel();
            completion.selected = completion.selected.checked_sub(1).unwrap_or(len - 1);
            context.request_repaint();
        }
        let accept = context.input_mut(|input| {
            input.consume_key(Modifiers::NONE, egui::Key::Enter)
                || input.consume_key(Modifiers::NONE, egui::Key::Tab)
        });
        if accept {
            let selected = completion.selected;
            self.apply_editor_completion(selected, context);
        }
    }

    fn show_preview(&mut self, ui: &mut egui::Ui, frame: Option<&eframe::Frame>, split_pane: bool) {
        self.preview_controls.available = Some(ui.available_rect_before_wrap());
        if self.document().kind().preview_only() && !self.source_preview_available() {
            self.hide_webview();
            self.show_asset_view(ui);
            return;
        }
        let bounds = ui.available_rect_before_wrap();
        self.show_document_preview(ui, frame, split_pane);
        self.show_vim_preview_focus(ui, preview_controls::Target::Source, bounds);
    }

    fn show_document_preview(
        &mut self,
        ui: &mut egui::Ui,
        frame: Option<&eframe::Frame>,
        split_pane: bool,
    ) {
        if self.pdfium_preview_requested() {
            self.hide_webview();
            if snapshot_scene_hides_preview_pages(self.snapshot_scene) {
                show_centered_preview_message(
                    ui,
                    if self.compilation_paused {
                        "Preview paused"
                    } else {
                        "Building preview…"
                    },
                    self.compile_indicator_spinning() && !self.compilation_paused,
                );
            } else {
                self.show_pdfium_view(ui, false);
            }
            return;
        }
        let status = self.preview_status_snapshot();
        if status.should_attempt_native {
            let available = ui.available_rect_before_wrap();
            let clip = ui.clip_rect();
            let (left_grip, bottom_grip) = panel_handles::native_preview_grips(
                split_pane,
                self.explorer.panel_visible(),
                self.bottom_panel.selected().is_some(),
                self.preview_source_popped_out(),
            );
            let rect = native_preview_content_rect(available, clip, left_grip, bottom_grip);
            let Some(native_rect) = egui_rect_to_native(ui.ctx(), rect) else {
                self.hide_webview();
                return;
            };
            trace_native_preview_bounds(ui.ctx(), available, clip, rect, native_rect);
            if self.update_webview(
                ui.ctx(),
                frame,
                rect,
                native_rect,
                ui.visuals().panel_fill,
                true,
            ) {
                let response = ui.allocate_rect(rect, Sense::hover());
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                crate::desktop_test::observe("preview.page", &response);
                let _ = response;
                ui.painter().rect_filled(rect, 0.0, preview_background(ui));
                return;
            }
        }
        self.hide_webview();
        if self.preview.content.is_disk_preview() {
            self.show_pdfium_view(ui, false);
        } else if let Some(reason) = self.preview_status_snapshot().failure_reason() {
            show_centered_preview_message(ui, &reason, false);
        } else {
            show_preview_transition(
                ui,
                self.compilation_paused,
                self.compile_indicator_spinning(),
            );
        }
    }

    fn record_status_transition(&mut self) {
        if self.tabs.is_empty() {
            return;
        }
        let status = self.status_preview().status;
        if self.recorded_status == Some(status) {
            return;
        }
        let kind = match status {
            PreviewStatus::Ready(_) => NoticeKind::Success,
            PreviewStatus::Error => NoticeKind::Error,
            PreviewStatus::Waiting | PreviewStatus::Compiling => NoticeKind::Info,
        };
        self.append_status_log(self.status_detail(), kind, status == PreviewStatus::Error);
        self.recorded_status = Some(status);
    }

    fn record_notice_transition(&mut self) {
        let Some(notice) = self.notice.as_ref() else {
            self.recorded_notice = None;
            return;
        };
        if self.recorded_notice.as_ref() == Some(notice) {
            return;
        }
        let notice = notice.clone();
        if notice.kind == NoticeKind::Error {
            self.recent_action = Some(RecentAction {
                notice: notice.clone(),
                expires: Instant::now() + ERROR_STATUS_DURATION,
            });
        }
        self.push_status_log(notice.message.clone(), notice.kind);
        self.recorded_notice = Some(notice);
    }

    pub(crate) fn report_action(&mut self, kind: NoticeKind, message: impl Into<String>) {
        self.record_notice_transition();
        let notice = Notice {
            message: message.into(),
            kind,
        };
        self.push_status_log(notice.message.clone(), kind);
        self.recorded_notice = Some(notice.clone());
        self.notice = Some(notice.clone());
        self.recent_action = Some(RecentAction {
            notice,
            expires: Instant::now()
                + if kind == NoticeKind::Error {
                    ERROR_STATUS_DURATION
                } else {
                    ACTION_STATUS_DURATION
                },
        });
        self.browser_repaint.request_repaint();
    }

    fn status_message(
        &self,
        now: Instant,
    ) -> (std::borrow::Cow<'_, str>, NoticeKind, Option<Duration>) {
        if let Some(action) = &self.recent_action
            && action.expires > now
        {
            return (
                action.notice.message.as_str().into(),
                action.notice.kind,
                Some(action.expires - now),
            );
        }
        if !self.tabs.is_empty()
            && let Some(entry) = self.status_log.front()
        {
            return (entry.detail.as_str().into(), entry.kind, None);
        }
        (self.status_detail().into(), NoticeKind::Info, None)
    }

    fn push_status_log(&mut self, detail: String, kind: NoticeKind) {
        self.append_status_log(detail, kind, true);
    }

    fn append_status_log(&mut self, detail: String, kind: NoticeKind, floating: bool) {
        push_status_log_entry(
            &mut self.status_log,
            StatusLogEntry {
                timestamp: current_timestamp(),
                input: if floating && self.settings.status_input {
                    self.status_input.clone()
                } else {
                    None
                },
                detail,
                kind,
                overlay_since: (floating && self.settings.floating_status_history)
                    .then(Instant::now),
            },
        );
    }

    fn document_extension_label(&self) -> Option<String> {
        if self.document().kind().is_typst() {
            return None;
        }
        self.document()
            .path()
            .as_ref()
            .and_then(|path| path.extension())
            .and_then(|extension| extension.to_str())
            .filter(|extension| !extension.is_empty())
            .map(|extension| format!(".{}", extension.to_ascii_lowercase()))
            .or_else(|| {
                Some(
                    match self.document().kind() {
                        DocumentKind::Tex => ".tex",
                        DocumentKind::Markdown => ".md",
                        DocumentKind::Text => ".txt",
                        DocumentKind::Pdf => ".pdf",
                        DocumentKind::Image => ".img",
                        DocumentKind::Typst => return None,
                    }
                    .to_owned(),
                )
            })
    }

    fn source_cursor_index(&self, context: &egui::Context) -> Option<usize> {
        self.document().kind().is_editable().then(|| {
            egui::text_edit::TextEditState::load(context, source_editor_id(context))
                .and_then(|state| state.cursor.char_range())
                .map_or(0, |range| range.primary.index.0)
        })
    }

    #[cfg(test)]
    fn cursor_coordinates(&self, context: &egui::Context) -> Option<(usize, usize)> {
        self.source_cursor_index(context)
            .map(|index| self.editor_data.line_column_at_char(index))
    }

    fn git_line_change_counts(&self) -> Option<crate::git::repository::diff::LineChangeCounts> {
        let path = self
            .document()
            .path()
            .as_deref()
            .filter(|_| self.document().kind().is_editable());
        self.git_editor
            .has_gutter(path)
            .then(|| self.git_editor.line_change_counts())
    }

    fn git_line_change_summary(
        context: &egui::Context,
        counts: crate::git::repository::diff::LineChangeCounts,
    ) -> egui::text::LayoutJob {
        use crate::git::repository::diff::ChangeKind;
        let mut job = egui::text::LayoutJob::default();
        let format = egui::TextFormat {
            font_id: egui::FontId::proportional(theme::TYPE.supporting),
            color: theme::palette(context).neutral,
            ..Default::default()
        };
        job.append("Git: ", 0.0, format.clone());
        for (index, (symbol, count, kind)) in [
            ("+", counts.added, ChangeKind::Added),
            ("~", counts.modified, ChangeKind::Modified),
            ("-", counts.deleted, ChangeKind::Deleted),
        ]
        .into_iter()
        .enumerate()
        {
            if index > 0 {
                job.append(" · ", 0.0, format.clone());
            }
            job.append(
                &format!("{symbol}{count}"),
                0.0,
                egui::TextFormat {
                    color: kind.color(context),
                    ..format.clone()
                },
            );
        }
        job
    }

    fn show_status_bar(&mut self, ui: &mut egui::Ui) -> status_overlay::Lane {
        self.record_status_transition();
        self.record_notice_transition();
        if self.tabs.is_empty() {
            return self.show_status_message(ui, None);
        }
        let (source_metrics, cursor_coordinates) = self.source_status(ui.ctx());
        let fallbacks = if self.snapshot_scene.is_some() {
            Vec::new()
        } else {
            self.non_preview_fallback_details(ui.ctx().system_theme())
        };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if self.document().kind().is_editable() {
                // This is intentionally the first right-to-left item: its
                // position is pinned to the window edge regardless of status
                // or notice length.
                ui.label(
                    RichText::new(format!(
                        "{} lines · {} chars",
                        source_metrics.line_count, source_metrics.char_count
                    ))
                    .size(theme::TYPE.supporting),
                );
            }
            if let Some((line, column)) = cursor_coordinates {
                ui.separator();
                native_hover_text(
                    ui.label(
                        RichText::new(format!("Ln {line}, Col {column}"))
                            .size(theme::TYPE.supporting)
                            .color(ui.visuals().weak_text_color()),
                    ),
                    "Cursor position",
                );
            }
            if !fallbacks.is_empty() {
                ui.separator();
                let count = fallbacks.len();
                let color = warning_color(ui.ctx());
                let fallback_detail = fallbacks.join("\n");
                native_hover_text(
                    ui.label(
                        RichText::new(count.to_string())
                            .size(theme::TYPE.supporting)
                            .strong()
                            .color(color),
                    ),
                    &fallback_detail,
                );
                native_hover_text(static_icon(ui, UiIcon::Warning, color), &fallback_detail);
            }
            if let Some(counts) = self.git_line_change_counts() {
                ui.separator();
                let summary = Self::git_line_change_summary(ui.ctx(), counts);
                native_hover_text(
                    ui.label(summary),
                    format!(
                        "Git changes in this document\n{} added, {} modified, {} deleted",
                        counts.added, counts.modified, counts.deleted
                    ),
                );
            }

            // This is intentionally the last right-to-left item: its child
            // layout claims the remaining space and pins the icon and message
            // to the far left edge, with the icon leading the text.
            let icon = if !self.may_run_compilation() && self.source_preview_available() {
                (UiIcon::Waiting, neutral_color(ui.ctx()))
            } else {
                match self.status_preview().status {
                    PreviewStatus::Waiting => (UiIcon::Waiting, neutral_color(ui.ctx())),
                    PreviewStatus::Compiling => (UiIcon::Refresh, info_color(ui.ctx())),
                    PreviewStatus::Ready(_) => (UiIcon::Check, success_color(ui.ctx())),
                    PreviewStatus::Error => (UiIcon::Warning, error_color(ui.ctx())),
                }
            };
            self.show_status_message(ui, Some(icon))
        })
        .inner
    }

    fn show_status_message(
        &mut self,
        ui: &mut egui::Ui,
        preview_icon: Option<(UiIcon, Color32)>,
    ) -> status_overlay::Lane {
        if self.vim_prompt_active() {
            return ui
                .with_layout(Layout::left_to_right(Align::Center), |ui| {
                    self.show_vim_mode_indicator(ui);
                    let lane = status_overlay::Lane::from_status_bar(ui);
                    self.show_vim_prompt(ui);
                    lane
                })
                .inner;
        }
        let (message, kind, remaining) = self.status_message(Instant::now());
        if let Some(remaining) = remaining {
            ui.ctx().request_repaint_after(remaining);
        }
        let message_color = if self.tabs.is_empty() && remaining.is_none() {
            ui.visuals().weak_text_color()
        } else {
            notice_color(kind, ui.ctx())
        };
        let message_layout = ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            self.show_vim_mode_indicator(ui);
            if kind == NoticeKind::Error {
                static_icon(ui, UiIcon::Warning, message_color);
            } else if let Some((icon, color)) = preview_icon {
                if matches!(self.status_preview().status, PreviewStatus::Ready(_))
                    && let Some(extension) = self.document_extension_label()
                {
                    ui.label(
                        RichText::new(extension)
                            .size(theme::TYPE.supporting)
                            .strong()
                            .color(color),
                    );
                } else {
                    static_icon(ui, icon, color);
                }
            }
            let lane = status_overlay::Lane::from_status_bar(ui);
            let response = ui.add(
                egui::Label::new(
                    RichText::new(message.as_ref())
                        .font(lane.font.clone())
                        .color(message_color),
                )
                .truncate()
                .selectable(false)
                .sense(Sense::click()),
            );
            (lane, response)
        });
        let (mut lane, status_response) = message_layout.inner;
        if status_response.has_focus() {
            ui.painter().rect_stroke(
                status_response.rect,
                2.0,
                ui.visuals().selection.stroke,
                egui::StrokeKind::Inside,
            );
        }
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe("status.history", &status_response);
        let tooltip = if status_response.hovered() {
            let shortcut = self
                .settings
                .effective_shortcuts()
                .egui(ShortcutAction::StatusHistory)
                .map_or_else(String::new, |chord| {
                    format!(" ({})", ui.ctx().format_shortcut(&chord))
                });
            format!("{message}\nRecent status{shortcut}")
        } else {
            String::new()
        };
        native_hover_text(status_response.clone(), tooltip);
        if self.settings.floating_status_history {
            lane.shown = Some(Notice {
                message: message.into_owned(),
                kind,
            });
        }
        if status_response.clicked() {
            self.open_status_history(status_response.rect.left_top());
        }
        lane
    }

    fn status_detail(&self) -> String {
        if self.tabs.is_empty() {
            return "Workspace ready · no open tabs".into();
        }
        if !self.may_run_compilation() && self.source_preview_available() {
            return "Automatic preview updates paused".to_owned();
        }
        if !self.source_preview_available() {
            return match (self.document().kind(), self.status_preview().status) {
                (DocumentKind::Tex | DocumentKind::Text, _) => "Text file ready".to_owned(),
                (DocumentKind::Image, PreviewStatus::Compiling) => "Decoding image".to_owned(),
                (DocumentKind::Image, PreviewStatus::Ready(_)) => "Image ready".to_owned(),
                (DocumentKind::Pdf, PreviewStatus::Compiling) => "Rendering PDF".to_owned(),
                (DocumentKind::Pdf, PreviewStatus::Ready(_)) => "Preview ready".to_owned(),
                (_, PreviewStatus::Error) => self
                    .notice
                    .as_ref()
                    .map(|notice| notice.message.clone())
                    .unwrap_or_else(|| "Could not open file".to_owned()),
                _ => "Opening file".to_owned(),
            };
        }
        match self.preview.status {
            PreviewStatus::Waiting => "Preview build queued".to_owned(),
            PreviewStatus::Compiling => "Compiling preview".to_owned(),
            PreviewStatus::Ready(elapsed) => preview_timing_label(DocumentKind::Typst, elapsed)
                .map_or_else(
                    || "Preview ready".to_owned(),
                    |timing| format!("Preview ready in {timing}"),
                ),
            PreviewStatus::Error => {
                crate::diagnostics::build_error_summary(&self.preview.diagnostics)
            }
        }
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn refresh_native_window_parent(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let parent = crate::native_window::for_viewport(context, context.viewport_id())
            .or_else(|| frame.and_then(crate::native_window::NativeWindowHandle::from_owner));
        let Some(parent) = parent else {
            return;
        };
        let changed = self
            .native_window_parent
            .as_ref()
            .is_some_and(|current| !current.is_same_window(&parent));
        if changed {
            // A recreated native viewport needs a fresh child WKWebView. The
            // Tinymist process and preview URL remain owned by this session.
            self.discard_webview();
            self.clear_pdf_views();
            self.preview.webview_state =
                ServiceState::Starting("Attaching preview to this document window".to_owned());
        }
        self.native_window_parent = Some(parent);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn refresh_native_window_parent(
        &mut self,
        _context: &egui::Context,
        _frame: Option<&eframe::Frame>,
    ) {
    }

    pub(crate) fn has_settings_update(&self) -> bool {
        self.tracking.history_changed || self.pending_settings.is_some()
    }

    pub(crate) fn has_shell_work(&self) -> bool {
        self.has_settings_update()
            || self.settings_open_request.is_some()
            || !self.pending_window_requests.is_empty()
            || !self.workspace_history_removals.is_empty()
            || self.process_close_answer().is_some()
    }

    #[cfg(feature = "profiling")]
    pub(crate) fn profile_tab_centers(&self) -> [Option<Pos2>; 3] {
        self.tabs.profile_tab_centers()
    }

    pub(crate) fn shell_signal(&self) -> (u64, bool, bool) {
        (
            self.document().key().epoch,
            self.is_dirty(),
            self.interactive_preview_active(),
        )
    }

    pub(crate) fn merge_settings_update(&mut self, target: &mut AppSettings) {
        self.tracking.history_changed = false;
        if let Some(edited) = self.pending_settings.take() {
            target.apply_edits(&self.settings, edited);
        }
    }

    pub(crate) fn take_workspace_history_removals(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.workspace_history_removals)
    }

    pub(crate) fn apply_workspace_history_removals(&mut self, roots: &[PathBuf]) {
        for root in roots {
            self.settings.forget_workspace(root);
            if let Some(settings) = &mut self.pending_settings {
                settings.forget_workspace(root);
            }
        }
    }

    pub(crate) fn apply_shared_settings(&mut self, settings: AppSettings, context: &egui::Context) {
        settings
            .validate()
            .unwrap_or_else(|error| panic!("Invalid shared settings: {error}"));
        self.invalidate_parked_panes();
        let enable_tex = settings.mitex_auto_enable && !self.settings.mitex_auto_enable;
        let snippets_changed = settings.snippets != self.settings.snippets
            || settings.snippet_presets != self.settings.snippet_presets;
        let autosave_changed = settings.auto_save != self.settings.auto_save
            || settings.auto_save_delay_ms != self.settings.auto_save_delay_ms;
        let dictionary_changed = settings.harper_dictionary != self.settings.harper_dictionary;
        let markdown_preamble_changed =
            settings.markdown_preamble != self.settings.markdown_preamble;
        self.settings = settings;
        if self.settings.background_parking_timeout().is_none()
            && std::mem::take(&mut self.background_activity).is_parked()
        {
            self.reset_parked_panes();
        }
        if markdown_preamble_changed {
            self.tabs.invalidate_markdown_pdf_outputs();
            if self.preview_document_kind() == DocumentKind::Markdown {
                let _ = self.compiler.pause(self.preview_document_revision());
                self.preview.content.invalidate();
                self.schedule_compile_now();
            }
        }
        self.writing.configure(
            &self.settings.harper_dictionary,
            self.settings.harper_ignore_capitalized_names,
            &self.settings.tex_prose_rules,
            &self.settings.harper_rule_overrides,
        );
        self.ltex.configure(&self.settings.ltex);
        if dictionary_changed {
            self.ltex.dictionary_changed();
            self.update_tex_diagnostics();
        }
        if snippets_changed {
            self.editor_completion = None;
            self.activity.completion = None;
        }
        crate::window_background::publish(context, self.settings.window_background);
        if enable_tex && self.tex_mode_available() {
            self.set_tex_mode(true, context);
        }
        if autosave_changed {
            self.reschedule_parked_autosave();
            let deadline = (self.settings.auto_save
                && self.document().path().is_some()
                && self.is_dirty())
            .then(|| {
                Instant::now() + Duration::from_millis(self.settings.auto_save_delay_ms.max(100))
            });
            self.set_active_autosave_deadline(deadline);
        }
        context.request_repaint();
    }
}

fn problem_row_jump_target(diagnostic: &Diagnostic, double_clicked: bool) -> Option<Diagnostic> {
    (double_clicked && diagnostic.location.is_some()).then(|| diagnostic.clone())
}

fn problem_row_double_clicked(response: &egui::Response) -> bool {
    response
        .ctx
        .pointer_latest_pos()
        .is_some_and(|position| response.rect.contains(position))
        && response.ctx.input(|input| {
            input
                .pointer
                .button_double_clicked(egui::PointerButton::Primary)
        })
}

impl eframe::App for EditorApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    fn raw_input_hook(&mut self, context: &egui::Context, _raw_input: &mut egui::RawInput) {
        let Some(settings) = self.pending_settings.take() else {
            return;
        };
        self.apply_shared_settings(settings, context);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if self.snapshot_scene.is_some() {
            return;
        }
        if let Err(error) = self
            .pending_settings
            .as_ref()
            .unwrap_or(&self.settings)
            .save(storage)
        {
            self.report_settings_persistence_error(error);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.ui_in_window(ui, Some(frame));
    }
}

impl EditorApp {
    /// Root passes supply their native frame. Deferred documents use their
    /// own retained platform parent, never the root's frame/window handle.
    pub(crate) fn ui_in_window(&mut self, ui: &mut egui::Ui, frame: Option<&eframe::Frame>) {
        let _span = crate::performance::span("ui.editor.pass");
        self.status_input = None;
        let context = ui.ctx().clone();
        if let Some(appearance) = theme::window_appearance_for(&context, context.viewport_id()) {
            theme::activate_window_appearance(&context, &appearance);
        }
        self.apply_child_actions(&context);
        self.auto_pair_input
            .begin_frame(context.cumulative_frame_nr());
        if context.input(|input| input.viewport().focused == Some(false)) {
            self.auto_pair_input.cancel();
        }
        ChildViewHost::resume_owner(&context);
        // Capture the exact platform parent before opening any popup viewport
        // or consuming native menu commands. Each EditorApp retains its own
        // parent and consequently its own Tinymist child webview.
        self.refresh_native_window_parent(&context, frame);
        self.update_file_drag_pointer(&context);
        if self.captures.has_pending_for("settings") {
            self.settings_visible = true;
        }
        // Keep a multi-window QA batch out of its own screenshots. Results are
        // still printed immediately, then surfaced in the UI once the last
        // requested viewport has completed.
        if !self.captures.has_pending() {
            for result in self.captures.drain_results() {
                self.notice = Some(match result.error {
                    Some(error) => Notice {
                        message: format!("UI screenshot failed: {error}"),
                        kind: NoticeKind::Error,
                    },
                    None => Notice {
                        message: format!("UI screenshot saved to {}", result.path.display()),
                        kind: NoticeKind::Success,
                    },
                });
            }
        }
        install_hover_runtime_config(
            &context,
            Duration::from_millis(self.settings.hover_delay_ms),
        );
        self.captures.set_manual_shortcut_override(
            self.settings
                .shortcut_overrides
                .get(ShortcutAction::CaptureUi)
                .map(|binding| binding.map(ShortcutChord::egui)),
        );
        if context.input(|input| input.viewport().focused == Some(true)) {
            if self.document_workflow.modal_focus.suspended() {
                self.document_workflow.modal_focus = crate::child_view::ModalFocus::default();
            }
            if self.rename_overlay_focus.suspended() {
                self.rename_overlay_focus = ModalFocus::default();
            }
        }
        let native_tooltip_id = native_hover_tooltip_id(&context);
        let geometry_id = tooltip_geometry_id(&context);
        let interaction_id = tooltip_interaction_id(&context);
        let dismissed_id = viewport_scoped_id(&context, "dismissed-tooltip-origin");
        let pointer = context.pointer_latest_pos();
        context.data_mut(|data| {
            if data
                .get_temp::<TooltipInteractionState>(interaction_id)
                .is_some_and(|state| state.dismissed())
                && let Some(geometry) = data.get_temp::<TooltipGeometry>(geometry_id)
            {
                data.insert_temp(dismissed_id, geometry.origin);
            }
            if data
                .get_temp::<Rect>(dismissed_id)
                .is_some_and(|origin| pointer.is_some_and(|pointer| !origin.contains(pointer)))
            {
                data.remove::<Rect>(dismissed_id);
            }
        });
        let scroll_dismissed = update_hover_scroll(&context);
        if scroll_dismissed {
            self.dismiss_hover_on_scroll(&context);
        }
        let tooltip_retained = !scroll_dismissed && native_tooltip_handoff_active(&context, true);
        clear_asset_hover_candidate(&context);
        if !tooltip_retained {
            self.diagnostic_tooltip = None;
            self.clear_asset_hover();
            context.data_mut(|data| {
                data.remove::<HoverTooltipOverlay>(native_tooltip_id);
                data.remove::<TooltipGeometry>(geometry_id);
                data.remove::<TooltipInteractionState>(interaction_id);
            });
        }
        self.poll_demo_file(&context);
        self.process_open_requests(&context);
        self.execute_pending_document_action(&context, frame);
        self.poll_font_catalog(&context);
        self.poll_package_catalog(&context);
        self.sync_runtime_settings(&context);
        if let Some(appearance) = theme::window_appearance_for(&context, context.viewport_id()) {
            theme::apply_window_appearance(ui, &appearance);
        }
        crate::frame_monitor::apply_caret_style(ui);
        crate::window_background::publish(&context, self.settings.window_background);
        crate::window_background::prepare(ui, self.settings.window_background);
        self.poll_overleaf(&context);
        self.advance_overleaf_cursor(&context);
        self.receive_compile_results();
        self.receive_asset_results(&context);
        self.poll_pdf_print(&context, frame);
        self.update_image_residency();
        self.receive_asset_thumbnail_results(&context);
        self.poll_export_dialog(&context);
        self.poll_tool_picker(&context);
        self.poll_document_dialog(&context);
        self.advance_history(&context);
        self.receive_tinymist_events(&context);
        self.tick_math_conversion_format();
        if !self.reading.asleep() || self.interactive_preview_requested() {
            self.tick_tinymist_recovery(&context);
        }
        self.receive_web_links(&context);
        if std::mem::take(&mut self.preview_controls.return_to_editor) {
            self.focus_source_editor(&context);
        }
        if self.settings.status_input {
            self.status_input = status_history::gesture(&context);
        }
        self.handle_shortcuts(&context, frame);
        // Menu-driven TextEdit commands may inject semantic events. Process
        // them after shortcut normalization so they reach the focused widget
        // unchanged during the UI pass below.
        self.process_native_menu_commands(&context, frame);
        if self.lifecycle.needs_visible_window() {
            // A New/Open queued during dormancy replaces the buffer before
            // services start, avoiding a throwaway untitled service generation.
            self.execute_pending_document_action(&context, frame);
            if self.lifecycle.activate() {
                self.reset_document_services();
                if !self.tabs.is_empty() {
                    self.schedule_compile_now();
                }
            }
        }
        self.execute_pending_app_popup_action(&context, frame);
        self.status_input = None;
        self.poll_hunk_action();
        self.poll_save(&context);
        self.poll_git_setup(&context);
        self.advance_workspace_switch(&context);
        self.poll_version_history(&context);
        self.tick_parked_autosave(&context);
        let drop_id = viewport_scoped_id(&context, "file-drop-target");
        context.data_mut(|data| data.remove::<FileDropTarget>(drop_id));
        let force_hover_id = viewport_scoped_id(&context, "force-pointer-tooltip");
        let force_hover = matches!(self.tooltip_request, Some(TooltipRequest::Pointer(pos)) if context.pointer_latest_pos() == Some(pos));
        context.data_mut(|data| data.insert_temp(force_hover_id, force_hover));
        self.handle_close_request(&context);
        self.update_title(&context);
        self.update_reading_mode(&context, Instant::now());
        if !self.reading.asleep() || self.overleaf_persistent_path(&self.workspace_root) {
            self.tick_workspace(&context);
        }
        if !self.reading.asleep() {
            self.tick_project_index(&context);
        }
        if self.settings.status_input {
            self.status_input = status_history::gesture(&context);
        }
        self.prepare_qa_scene(&context);
        if self.snapshot_scene == Some(UiSnapshotScene::Icons) {
            self.hide_webview();
            icon_sheet::show(ui);
            return;
        }
        if self.snapshot_scene.is_none() && (!self.reading.asleep() || self.git.operation_busy()) {
            // Advance the Git model independently of the Explorer body's
            // collapsed state. A collapsed section still needs to collect
            // completed jobs and propagate fresh file/gutter status.
            self.git
                .set_local_copy_pending(self.overleaf_local_copy_pending());
            self.git
                .set_configuration_pending(self.git_setup.applying());
            self.git.poll(&context, &self.workspace_root);
            if self.git.take_status_changed() {
                self.git_editor.request_refresh();
                self.invalidate_parked_panes();
            }
            let document = &self.tabs.current_record().document;
            let projected = document.config().is_some();
            let projection = if projected {
                document.canonical_snapshot().ok()
            } else {
                None
            };
            self.git_editor.tick(
                &context,
                &self.workspace_root,
                document.path().as_deref().filter(|_| {
                    document.kind().is_editable() && (!projected || projection.is_some())
                }),
                document.key(),
                document.source(),
                projection.as_ref(),
            );
            self.tick_git_file_diff(&context);
        }
        self.record_status_transition();
        self.record_notice_transition();

        egui::Panel::top("toolbar")
            .exact_size(METRICS.chrome.toolbar_height)
            .show(ui, |ui| self.show_toolbar(ui, frame));
        let status_panel = egui::Panel::bottom("status-bar")
            .exact_size(METRICS.chrome.status_height)
            .show(ui, |ui| self.show_status_bar(ui));
        let mut above_status_bar = ui.available_rect_before_wrap().intersect(ui.clip_rect());
        let status_lane = status_panel.inner;
        self.terminal.sync_theme(ui);
        self.terminal
            .set_visible(self.bottom_panel.selected() == Some(PanelTab::Terminal));
        self.terminal.poll_bells();
        if let Some(action) = self.terminal.take_link_action() {
            self.follow_terminal_link(action);
        }
        let content_hidden = self.show_bottom_panel_container(ui);
        if content_hidden {
            self.reset_parked_source();
            self.parked_explorer.reset();
            if !self.preview_source_popped_out() {
                self.hide_webview();
            }
        } else {
            // Resolve viewport-scoped IDs outside Context memory callbacks.
            let panel_id = explorer_panel_id(&context);
            let editor_id = editor_panel_id(&context);
            let content_rect = ui.available_rect_before_wrap().intersect(ui.clip_rect());
            if self.explorer.panel_visible() {
                let persisted_width = egui::PanelState::load(&context, panel_id)
                    .map_or(METRICS.chrome.explorer_default_width, |state| {
                        state.size().x
                    });
                let startup_width = self
                    .explorer
                    .startup_width(persisted_width, METRICS.chrome.explorer_default_width);
                if let Some(width) = startup_width.or_else(|| self.explorer.take_restored_width())
                    && let Some(state) = egui::PanelState::load(&context, panel_id)
                {
                    let outer_rect = explorer_width_restored_rect(state.outer_rect, width);
                    context.data_mut(|data| {
                        data.insert_persisted(panel_id, egui::PanelState { outer_rect });
                    });
                }
                let explorer_panel = egui::Panel::left(panel_id)
                    .frame(theme::content_panel_frame(ui.style()))
                    .resizable(true)
                    .default_size(METRICS.chrome.explorer_default_width)
                    .min_size(METRICS.chrome.explorer_min_width)
                    .show(ui, |ui| self.show_workspace_or_snapshot(ui));
                // Leave both comparison markers visible and clickable, including
                // when hovering a status would put its dismiss button over one.
                if let Some(bottom) = explorer_panel.inner {
                    above_status_bar.min.y =
                        above_status_bar.top().max(bottom + theme::SPACE.small);
                }
                let divider =
                    panel_handles::divider_rect(explorer_panel.response.rect, content_rect);
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                panel_handles::observe(
                    "divider.explorer",
                    &explorer_panel.response,
                    panel_id,
                    divider,
                    false,
                    false,
                );
                panel_handles::paint(
                    ui,
                    panel_handles::panel_center(ui, divider, false),
                    false,
                    divider.y_range(),
                    panel_handles::panel_divider(ui, panel_id),
                );
                if let Some(state) = egui::PanelState::load(&context, panel_id) {
                    self.explorer.remember_width(state.size().x);
                }
            } else {
                self.parked_explorer.reset();
            }
            use workspace_view::ContentView;
            let content_view = workspace_view::content_view(
                self.tabs.is_empty(),
                self.document().kind(),
                self.source_preview_available(),
                self.view_mode,
                self.preview_source_popped_out(),
            );
            if !matches!(content_view, ContentView::Source | ContentView::SplitSource) {
                self.reset_parked_source();
            }
            let layout = theme::split_pane_layout(ui.available_width());
            let independent = self.settings.independent_main_dividers
                && matches!(
                    content_view,
                    ContentView::SplitSource | ContentView::SplitAsset
                );
            let previous_editor = independent
                .then(|| egui::PanelState::load(&context, editor_id))
                .flatten();
            let editor_available = ui.available_rect_before_wrap();
            let editor_maximum = panel_handles::editor_maximum(
                editor_available,
                layout.editor_maximum,
                previous_editor.map(|state| state.outer_rect),
                independent,
            );
            if let Some(mut editor) = previous_editor
                && let Some(rect) = panel_handles::compensated_editor_rect(
                    editor.outer_rect,
                    editor_available,
                    layout.editor_minimum,
                    editor_maximum,
                )
            {
                // Compare with the last actual split pane, including when
                // Explorer changed while Code/Preview-only views were shown.
                editor.outer_rect = rect;
                context.data_mut(|data| data.insert_persisted(editor_id, editor));
            }
            if !self.pdfium_preview_requested() {
                self.pdfium_preview = Default::default();
            }
            if !self.pdfium_asset_requested() {
                self.pdfium_asset = Default::default();
            }
            match content_view {
                ContentView::Empty | ContentView::Source | ContentView::Asset => {
                    if !self.preview_source_popped_out() {
                        self.hide_webview();
                    }
                    egui::CentralPanel::default()
                        .frame(theme::content_panel_frame(ui.style()))
                        .show(ui, |ui| match content_view {
                            ContentView::Empty => self.show_empty_workspace(ui, frame),
                            ContentView::Asset if self.preview_asset_popped_out() => {
                                ui.weak("Preview is open in its own window");
                            }
                            ContentView::Asset => self.show_asset_view(ui),
                            _ => self.show_source_or_snapshot(ui),
                        });
                }
                ContentView::SplitSource | ContentView::SplitAsset => {
                    let editor_panel = egui::Panel::left(editor_panel_id(&context))
                        .frame(theme::content_panel_frame(ui.style()))
                        .resizable(true)
                        .default_size(layout.editor_width)
                        .min_size(layout.editor_minimum)
                        .max_size(editor_maximum)
                        .show(ui, |ui| {
                            if content_view == ContentView::SplitAsset {
                                if self.preview_asset_popped_out() {
                                    ui.weak("Preview is open in its own window");
                                } else {
                                    self.show_asset_view(ui);
                                }
                            } else {
                                self.show_source_or_snapshot(ui);
                            }
                        });
                    let divider =
                        panel_handles::divider_rect(editor_panel.response.rect, content_rect);
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    panel_handles::observe(
                        "divider.editor",
                        &editor_panel.response,
                        editor_id,
                        divider,
                        false,
                        false,
                    );
                    panel_handles::paint(
                        ui,
                        panel_handles::panel_center(ui, divider, false),
                        false,
                        divider.y_range(),
                        panel_handles::panel_divider(ui, editor_panel_id(&context)),
                    );
                    egui::CentralPanel::default()
                        .frame(theme::content_panel_frame(ui.style()).inner_margin(0.0))
                        .show(ui, |ui| self.show_preview(ui, frame, true));
                }
                ContentView::Preview => {
                    egui::CentralPanel::default()
                        .frame(theme::content_panel_frame(ui.style()).inner_margin(0.0))
                        .show(ui, |ui| self.show_preview(ui, frame, false));
                }
            }
        }
        let drop_id = viewport_scoped_id(&context, "explorer-source-drop");
        context.data_mut(|data| data.remove::<(PathBuf, Pos2)>(drop_id));
        self.poll_synctex(&context);
        self.symbol_drawing.poll();
        if !self.reading.asleep() && !self.history_run.deferring(self.document().key()) {
            self.update_writing_checks(&context);
            self.update_ltex_checks(&context);
        }
        self.tick_bibliography(&context);
        self.tick_local_formatting(&context);
        self.prepare_diagnostic_visibility(Some(&context));
        if self.update_liquid() {
            context.request_repaint_of(scoped_child_viewport_id(&context, liquid::SALT));
        }
        if self.update_diagnostic_fix() {
            context.request_repaint_of(scoped_child_viewport_id(&context, diagnostic_fix::SALT));
        }
        if self.update_tex_refactor() {
            context.request_repaint_of(scoped_child_viewport_id(&context, tex_refactor::SALT));
        }
        self.update_autofix(&context);
        crate::resource_repair::poll();
        self.handle_dropped_file(&context);
        self.update_asset_hover(&context);
        self.refresh_diagnostic_tooltip(&context);
        self.focus_requested_tooltip(&context);
        self.show_app_popup_window(&context);
        self.show_preview_controls(&context, false);
        self.show_preview_window(&context);
        self.show_template_picker(&context);
        self.show_encoding_import(&context);
        self.show_rename_dialog(&context);
        self.show_overleaf_file_dialog(&context);
        self.show_table_editor_window(&context);
        self.show_latexdiff(&context, frame);
        self.show_tex_documentation(&context);
        self.show_citation(&context, frame);
        self.show_git_setup(&context);
        self.show_window_theme(&context);
        self.show_overleaf(&context);
        self.show_workspace_sync(&context);
        self.poll_biber_cache(&context);
        self.show_liquid_review(&context);
        self.show_diagnostic_fix(&context);
        self.show_tex_refactor(&context);
        self.show_app_modal_window(&context);
        self.show_asset_hover_window(&context);
        self.show_diagnostic_tooltip_window(&context);
        self.show_settings_window(&context, frame);
        self.show_snippet_editor_window(&context);
        self.show_shortcut_editor_window(&context);
        self.show_typst_overrides_window(&context);
        self.show_workspace_chooser(&context);
        self.show_package_manager_window(&context);
        self.reconcile_child_view_lifecycles(&context);
        self.auto_pair_input
            .end_frame(context.cumulative_frame_nr());
        // Every transaction is observed, including edits introduced by new
        // commands which do not explicitly request immediate service updates.
        self.mark_edited();
        self.sync_preview_visibility();
        self.prepare_hidden_preview(&context, frame);
        if !self.history_run.deferring(self.document().key()) {
            self.tick_preview_follow(&context);
        }
        self.tick_autosave(&context);
        self.tick_disk_preview(&context);
        self.tick_history_restore(&context);
        if !self.history_run.deferring(self.document().key()) {
            self.tick_compile(&context);
        }
        if self.snapshot_scene.is_none() {
            self.record_notice_transition();
            self.record_activity_failures();
        }
        // Warming zoom pixels can synchronize WebKit/AppKit on this thread.
        // Keep the accepted screenshot usable and warm its replacement after
        // finite editor feedback ends, rather than interrupting the animation.
        #[cfg(target_os = "macos")]
        {
            self.webview_snapshot
                .set_capture_deferred(editor_particles::active(
                    &context,
                    source_editor_id(&context),
                    self.document().key(),
                ));
            self.webview_snapshot.poll(&context);
        }
        let now = Instant::now();
        self.status_input = None;
        let _floating_status =
            if self.settings.floating_status_history && self.snapshot_scene.is_none() {
                self.status_overlay.show(
                    &context,
                    &status_lane,
                    above_status_bar,
                    &mut self.status_log,
                    now,
                    self.settings.floating_status,
                )
            } else {
                self.status_overlay.release_hold(
                    &mut self.status_log,
                    now,
                    self.settings.floating_status,
                );
                (0, None)
            };
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        self.publish_desktop_inspection(
            &context,
            &status_lane,
            above_status_bar.bottom(),
            _floating_status,
        );
    }

    fn reconcile_child_view_lifecycles(&self, context: &egui::Context) {
        let overlay_id = native_hover_tooltip_id(context);
        let retained_hover =
            context.data(|data| data.get_temp::<HoverTooltipOverlay>(overlay_id).is_some());
        let deterministic_tooltip = matches!(
            self.snapshot_scene,
            Some(UiSnapshotScene::DiagnosticTooltip | UiSnapshotScene::FunctionTooltip)
        );
        let preview_window = scoped_child_viewport_id(context, "preview-window");
        let source_popup_window = self
            .app_popup
            .as_ref()
            .and_then(AppPopup::preview_source_window);
        if source_popup_window != Some(preview_window) {
            ChildViewHost::close_viewport(
                context,
                crate::child_view::child_viewport_id(preview_window, "tiptoptyp-popup-overlay"),
            );
        }
        for (visible, salt) in [
            (self.shortcut_editor_visible, "tiptoptyp-shortcuts"),
            (self.typst_overrides_visible, "tiptoptyp-typst-overrides"),
            (self.packages_visible, "tiptoptyp-packages"),
            (self.encoding_import.is_some(), "tiptoptyp-encoding-import"),
            (self.git_setup.visible(), git_setup::SALT),
            (self.window_theme_scope.is_some(), window_theme::SALT),
            (self.template_picker.is_some(), "tiptoptyp-templates"),
            (
                !matches!(self.app_popup, None | Some(AppPopup::GitChunk { .. }))
                    && source_popup_window.is_none_or(|window| window == context.viewport_id()),
                "tiptoptyp-popup-overlay",
            ),
            (self.asset_hover.is_some(), "asset-hover-overlay"),
            (
                self.diagnostic_tooltip.is_some() || retained_hover || deterministic_tooltip,
                "diagnostic-tooltip-overlay",
            ),
        ] {
            if !visible {
                ChildViewHost::close(context, salt);
            }
        }
    }
}

fn make_preview_texture(
    context: &egui::Context,
    owner: tiptoptyp_core::document::WindowSessionId,
    key: ArtifactKey,
    index: usize,
    page: PreviewPage,
    dark: bool,
) -> PreviewTexture {
    let PreviewPage { size, rgba } = page;
    let rgba: Arc<[u8]> = rgba.into();
    let pixels = if dark {
        dark_preview_rgba(&rgba)
    } else {
        rgba.to_vec()
    };
    let texture = context.load_texture(
        format!("image-{}-{}-{index}", key.revision, key.generation),
        preview_color_image(size, &pixels),
        TextureOptions::LINEAR,
    );
    let lease = crate::image_residency::admit(
        owner,
        rgba.len(),
        pixels.len(),
        crate::worker::RepaintTarget::current(context),
        true,
    );
    PreviewTexture {
        size,
        resident: Some(ResidentPreviewTexture {
            raster_size: size,
            rgba,
            texture,
            lease,
        }),
    }
}

fn preview_color_image(size: [usize; 2], rgba: &[u8]) -> ColorImage {
    ColorImage::from_rgba_unmultiplied(size, rgba)
}

fn take_ready_export(
    pending: &mut Option<PendingExport>,
    source: PdfSource,
    document_revision: u64,
    artifact_key: Option<ArtifactKey>,
) -> Option<PendingExport> {
    let export = pending.as_ref()?;
    if export.source != source {
        pending.take();
        return None;
    }
    let ready = artifact_key.is_some_and(|key| {
        key.revision == document_revision
            && export
                .after_artifact_generation
                .is_none_or(|generation| key.generation > generation)
    });
    if ready { pending.take() } else { None }
}

fn paint_editor_line_backgrounds(
    ui: &egui::Ui,
    output: &egui::text_edit::TextEditOutput,
    viewport: Rect,
    current_line: Option<usize>,
    line_rows: &[Range<usize>],
    slot: egui::layers::ShapeIdx,
) {
    let mut shapes = Vec::new();

    if let Some(line) = current_line {
        let fill = theme::palette(ui.ctx()).active_row;
        push_editor_line_fill(&mut shapes, output, viewport, line_rows, line, fill, None);
    }

    ui.painter()
        .with_clip_rect(viewport)
        .set(slot, egui::Shape::Vec(shapes));
}

fn push_editor_line_fill(
    shapes: &mut Vec<egui::Shape>,
    output: &egui::text_edit::TextEditOutput,
    viewport: Rect,
    line_rows: &[Range<usize>],
    line: usize,
    fill: Color32,
    marker: Option<Color32>,
) {
    let Some(rows) = line_rows.get(line) else {
        return;
    };
    let mut combined = Rect::NOTHING;
    for row in &output.galley.rows[rows.clone()] {
        let row_rect = row.rect().translate(output.galley_pos.to_vec2());
        let rect = editor_surface::line_background_rect(viewport, row_rect);
        if !rect.is_positive() {
            continue;
        }
        combined = combined.union(rect);
        shapes.push(egui::Shape::rect_filled(rect, 0.0, fill));
    }
    if let Some(marker) = marker
        && combined.is_positive()
    {
        let marker_rect = Rect::from_min_max(
            combined.left_top(),
            Pos2::new(
                combined.left() + METRICS.editor.diagnostic_marker_width,
                combined.bottom(),
            ),
        );
        shapes.push(egui::Shape::rect_filled(
            marker_rect,
            METRICS.editor.diagnostic_marker_radius,
            marker,
        ));
    }
}

#[cfg(test)]
fn line_index_at_char(source: &str, char_index: usize) -> usize {
    source
        .chars()
        .take(char_index)
        .filter(|character| *character == '\n')
        .count()
}

fn line_column_at_char(source: &str, char_index: usize) -> (usize, usize) {
    let mut line = 1;
    let mut column = 1;
    for character in source.chars().take(char_index) {
        if character == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line, column)
}

fn completion_requested_after_events(events: &[egui::Event]) -> bool {
    events.iter().any(|event| match event {
        egui::Event::Text(text) => text.chars().last().is_some_and(|character| {
            character.is_alphanumeric()
                || matches!(
                    character,
                    '_' | '-' | '.' | '#' | '@' | ':' | '/' | '\\' | ' ' | '"'
                )
        }),
        egui::Event::Key {
            key: egui::Key::Backspace | egui::Key::Delete,
            pressed: true,
            modifiers,
            ..
        } => !modifiers.command && !modifiers.ctrl && !modifiers.alt,
        _ => false,
    })
}

#[allow(clippy::too_many_arguments)]
fn completion_response_matches(
    pending: &EditorCompletionState,
    generation: Generation,
    uri: &str,
    version: i32,
    request_token: u64,
    active_generation: Option<Generation>,
    active_uri: Option<&str>,
    active_version: i32,
) -> bool {
    matches!(
        &pending.provenance,
        CompletionProvenance::Server {
            generation: pending_generation,
            uri: pending_uri,
            request_token: pending_request_token,
        } if *pending_generation == generation
            && pending_uri == uri
            && *pending_request_token == request_token
    ) && pending.version == version
        && active_generation == Some(generation)
        && active_uri == Some(uri)
        && active_version == version
}

fn editor_surface_rect(editor_rect: Rect, viewport_rect: Rect) -> Rect {
    editor_rect.union(viewport_rect)
}

#[derive(Clone)]
struct StickyContextEditorSnapshot {
    galley: Arc<egui::Galley>,
    galley_pos: Pos2,
    line_rows: Arc<[Range<usize>]>,
    scroll_lines: Arc<[StickyContextScrollLine]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct StickyContextScrollLine {
    top: f32,
    anchor: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct StickyContextOverlayGeometry {
    anchor: Pos2,
    width: f32,
    max_height: f32,
}

fn sticky_context_overlay_geometry(
    viewport: Rect,
    _find_overlay: Option<Rect>,
) -> Option<StickyContextOverlayGeometry> {
    if !viewport.is_positive() {
        return None;
    }
    let anchor = viewport.left_top();
    let width = viewport.width();
    let available_height = viewport.bottom() - anchor.y;
    let max_height = available_height.min(viewport.height() * STICKY_CONTEXT_MAX_VIEWPORT_FRACTION);
    (width > 1.0 && max_height > 1.0).then_some(StickyContextOverlayGeometry {
        anchor,
        width,
        max_height,
    })
}

fn sticky_context_jump_target(row: &StickyContextRow, clicked: bool) -> Option<usize> {
    clicked.then_some(row.char_index)
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct EditorGutterGeometry {
    line_number_right: f32,
    separator_x: f32,
}

fn editor_gutter_geometry(galley_x: f32) -> EditorGutterGeometry {
    EditorGutterGeometry {
        line_number_right: galley_x - METRICS.editor.line_number_right_gap,
        separator_x: galley_x - METRICS.editor.line_number_separator_gap,
    }
}

fn sticky_context_source_row_bounds(
    snapshot: &StickyContextEditorSnapshot,
    one_based_line: usize,
) -> Option<(f32, f32)> {
    let visual_rows = snapshot.line_rows.get(one_based_line.checked_sub(1)?)?;
    let first = snapshot.galley.rows.get(visual_rows.start)?.rect();
    let last = snapshot
        .galley
        .rows
        .get(visual_rows.end.checked_sub(1)?)?
        .rect();
    (last.bottom() > first.top()).then_some((first.top(), last.bottom()))
}

struct StickyContextRenderRow<'a> {
    row: &'a StickyContextRow,
    source_top: f32,
    height: f32,
}

fn sticky_context_push_offset(boundary_top: f32, group_top: f32, group_height: f32) -> f32 {
    (boundary_top - (group_top + group_height)).min(0.0)
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct StickyContextMotionRow {
    end_line: usize,
    height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct StickyContextMotion {
    offset: f32,
    clip_top: f32,
}

#[derive(Debug, Clone, PartialEq)]
struct StickyContextMotionLayout {
    rows: Vec<StickyContextMotion>,
    visible_bottom: f32,
}

fn sticky_context_motion_layout(
    rows: &[StickyContextMotionRow],
    overlay_top: f32,
    mut boundary_top: impl FnMut(usize) -> Option<f32>,
) -> StickyContextMotionLayout {
    let mut motion = vec![
        StickyContextMotion {
            offset: 0.0,
            clip_top: overlay_top,
        };
        rows.len()
    ];
    let mut destination_top = overlay_top;
    let mut visible_bottom = overlay_top;
    let mut start = 0;
    while start < rows.len() {
        let end_line = rows[start].end_line;
        let mut end = start + 1;
        while end < rows.len() && rows[end].end_line == end_line {
            end += 1;
        }
        let height = rows[start..end].iter().map(|row| row.height).sum::<f32>();
        let offset = boundary_top(end_line)
            .map(|boundary| sticky_context_push_offset(boundary, destination_top, height))
            .unwrap_or(0.0);
        motion[start..end].fill(StickyContextMotion {
            offset,
            // A context ending on its own moves underneath all preceding
            // sticky rows. Rows sharing an ending boundary form one cohort,
            // retain their relative positions, and leave together.
            clip_top: destination_top,
        });
        visible_bottom = visible_bottom.max(destination_top + height + offset);
        destination_top += height;
        start = end;
    }
    StickyContextMotionLayout {
        rows: motion,
        visible_bottom,
    }
}

fn sticky_context_row_reached_boundary(
    source_top: f32,
    overlay_top: f32,
    preceding_sticky_height: f32,
) -> bool {
    source_top <= overlay_top + preceding_sticky_height
}

fn sticky_context_visible_rows<'a>(
    rows: &'a [StickyContextRow],
    snapshot: &StickyContextEditorSnapshot,
    overlay_top: f32,
    max_height: f32,
) -> Vec<StickyContextRenderRow<'a>> {
    let mut visible = Vec::new();
    let mut height = 0.0;
    for row in rows {
        let Some((source_top, source_bottom)) =
            sticky_context_source_row_bounds(snapshot, row.line)
        else {
            continue;
        };
        let row_height = source_bottom - source_top;
        let source_screen_top = source_top + snapshot.galley_pos.y;
        if !sticky_context_row_reached_boundary(source_screen_top, overlay_top, height) {
            break;
        }
        if height + row_height > max_height {
            break;
        }
        visible.push(StickyContextRenderRow {
            row,
            source_top,
            height: row_height,
        });
        height += row_height;
    }
    visible
}

fn sticky_context_stacked_scroll_anchor(
    viewport_top: f32,
    max_height: f32,
    mut anchor_at_boundary: impl FnMut(f32) -> Option<usize>,
    mut stack_at_anchor: impl FnMut(usize) -> StickyContextStackProbe,
) -> Option<usize> {
    let mut boundary = viewport_top;
    let mut retained = None;
    for _ in 0..STICKY_CONTEXT_STACK_RESOLUTION_LIMIT {
        let anchor = anchor_at_boundary(boundary)?;
        let mut candidate = stack_at_anchor(anchor);
        candidate.height = candidate.height.clamp(0.0, max_height);
        if retained
            .as_ref()
            .is_none_or(|(_, current)| sticky_context_probe_supersedes(current, &candidate))
        {
            retained = Some((anchor, candidate));
        }
        // Probing at the bottom of the accumulated stack can land just after
        // a short declaration. Keep a strict-prefix result from erasing the
        // context already found, while still admitting a divergent sibling.
        let (_, retained_probe) = retained.as_ref()?;
        let next_boundary = boundary.max(viewport_top + retained_probe.height);
        if (next_boundary - boundary).abs() <= 0.5 {
            return retained.map(|(anchor, _)| anchor);
        }
        boundary = next_boundary;
    }
    retained.map(|(anchor, _)| anchor)
}

#[derive(Debug, Clone, PartialEq)]
struct StickyContextStackProbe {
    /// Identity of each visible row, ordered outermost to innermost.
    signature: Vec<(usize, usize)>,
    height: f32,
}

fn sticky_context_probe_supersedes(
    current: &StickyContextStackProbe,
    candidate: &StickyContextStackProbe,
) -> bool {
    let candidate_is_strict_prefix = candidate.signature.len() < current.signature.len()
        && current.signature[..candidate.signature.len()] == candidate.signature;
    !candidate_is_strict_prefix
}

fn sticky_context_rows_for_snapshot(
    query: &StickyContextQuery<'_>,
    snapshot: &StickyContextEditorSnapshot,
    viewport_top: f32,
    max_height: f32,
) -> Option<Vec<StickyContextRow>> {
    let mut rows_by_anchor = BTreeMap::new();
    let anchor = sticky_context_stacked_scroll_anchor(
        viewport_top,
        max_height,
        |boundary| {
            sticky_context_scroll_anchor(&snapshot.scroll_lines, boundary - snapshot.galley_pos.y)
        },
        |anchor| {
            let rows = rows_by_anchor
                .entry(anchor)
                .or_insert_with(|| query.rows(anchor));
            let visible = sticky_context_visible_rows(rows, snapshot, viewport_top, max_height);
            StickyContextStackProbe {
                signature: visible
                    .iter()
                    .map(|row| (row.row.line, row.row.char_index))
                    .collect(),
                height: visible.iter().map(|row| row.height).sum(),
            }
        },
    )?;
    Some(
        rows_by_anchor
            .remove(&anchor)
            .unwrap_or_else(|| query.rows(anchor)),
    )
}

fn sticky_context_shadow(dark_mode: bool) -> egui::epaint::Shadow {
    egui::epaint::Shadow {
        offset: [0, 2],
        blur: 6,
        spread: 0,
        color: Color32::from_black_alpha(if dark_mode { 40 } else { 24 }),
    }
}

fn sticky_context_shadow_clip(overlay: Rect, viewport: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(viewport.left(), overlay.bottom()),
        viewport.right_bottom(),
    )
}

fn sticky_context_opaque_cover(overlay: Rect, viewport: Rect) -> Rect {
    Rect::from_min_max(
        overlay.min,
        Pos2::new(
            overlay.right(),
            (overlay.bottom() + STICKY_CONTEXT_BOTTOM_COVER).min(viewport.bottom()),
        ),
    )
}

fn show_sticky_context_overlay(
    context: &egui::Context,
    viewport: Rect,
    find_overlay: Option<Rect>,
    rows: &[StickyContextRow],
    snapshot: &StickyContextEditorSnapshot,
    line_numbers: bool,
    border: Stroke,
) -> Option<usize> {
    let geometry = sticky_context_overlay_geometry(viewport, find_overlay)?;
    if rows.is_empty() {
        return None;
    }

    let visible_rows =
        sticky_context_visible_rows(rows, snapshot, geometry.anchor.y, geometry.max_height);
    if visible_rows.is_empty() {
        return None;
    }
    let motion_rows = visible_rows
        .iter()
        .map(|row| StickyContextMotionRow {
            end_line: row.row.end_line,
            height: row.height,
        })
        .collect::<Vec<_>>();
    let motion = sticky_context_motion_layout(&motion_rows, geometry.anchor.y, |end_line| {
        sticky_context_source_row_bounds(snapshot, end_line)
            .map(|(top, _)| top + snapshot.galley_pos.y)
    });
    let overlay_height = motion.visible_bottom - geometry.anchor.y;
    if overlay_height <= 0.0 {
        return None;
    }

    let mut jump_target = None;
    egui::Area::new(viewport_scoped_id(context, "sticky-context-overlay"))
        // Find/Replace is Foreground. Distinct orders keep it above sticky
        // rows even after egui promotes a clicked sticky Area to the top.
        .order(egui::Order::Middle)
        .fixed_pos(geometry.anchor)
        .fade_in(false)
        .constrain_to(viewport)
        .show(context, |ui| {
            ui.set_min_size(Vec2::new(geometry.width, overlay_height));
            let overlay =
                Rect::from_min_size(geometry.anchor, Vec2::new(geometry.width, overlay_height));
            let shadow_clip = sticky_context_shadow_clip(overlay, viewport);
            ui.painter()
                .with_clip_rect(shadow_clip)
                .add(sticky_context_shadow(ui.visuals().dark_mode).as_shape(overlay, 0));
            ui.painter().rect_filled(
                sticky_context_opaque_cover(overlay, viewport),
                0.0,
                ui.visuals().text_edit_bg_color(),
            );

            let gutter = editor_gutter_geometry(snapshot.galley_pos.x);
            if line_numbers {
                ui.painter().line_segment(
                    [
                        Pos2::new(gutter.separator_x, overlay.top()),
                        Pos2::new(gutter.separator_x, overlay.bottom()),
                    ],
                    Stroke::new(
                        METRICS.editor.line_number_separator_width,
                        ui.visuals().widgets.noninteractive.bg_stroke.color,
                    ),
                );
            }

            let mut destination_top = overlay.top();
            for (visible, motion) in visible_rows.into_iter().zip(motion.rows) {
                let row = visible.row;
                let row_rect = Rect::from_min_size(
                    Pos2::new(overlay.left(), destination_top + motion.offset),
                    Vec2::new(overlay.width(), visible.height),
                );
                let visible_rect = row_rect.intersect(Rect::from_min_max(
                    Pos2::new(overlay.left(), motion.clip_top),
                    overlay.right_bottom(),
                ));
                if visible_rect.is_positive() {
                    let response = ui.interact(
                        visible_rect,
                        ui.id()
                            .with(("sticky-context-row", row.line, row.char_index)),
                        Sense::click(),
                    );
                    if response.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }

                    let painter = ui
                        .painter()
                        .with_clip_rect(visible_rect.intersect(viewport));
                    painter.galley(
                        Pos2::new(snapshot.galley_pos.x, row_rect.top() - visible.source_top),
                        Arc::clone(&snapshot.galley),
                        ui.visuals().text_color(),
                    );
                    if line_numbers {
                        let number = painter.layout_no_wrap(
                            row.line.to_string(),
                            theme::editor_font(),
                            ui.visuals().weak_text_color(),
                        );
                        let source_row =
                            &snapshot.galley.rows[snapshot.line_rows[row.line - 1].start];
                        painter.galley(
                            line_number_position(
                                gutter.line_number_right,
                                row_rect.top(),
                                source_row,
                                &number,
                            ),
                            number,
                            ui.visuals().weak_text_color(),
                        );
                    }
                    if let Some(target) = sticky_context_jump_target(row, response.clicked()) {
                        jump_target = Some(target);
                    }
                }
                destination_top += visible.height;
            }
            ui.painter().line_segment(
                [overlay.left_bottom(), overlay.right_bottom()],
                ui.visuals().widgets.noninteractive.bg_stroke,
            );
            for segment in editor_surface::sticky_border_segments(overlay, viewport, border.width) {
                ui.painter()
                    .with_clip_rect(viewport)
                    .line_segment(segment, border);
            }
        });
    jump_target
}

fn editor_char_range_rect(output: &egui::text_edit::TextEditOutput, range: &Range<usize>) -> Rect {
    let start = output
        .galley
        .pos_from_cursor(CCursor::new(range.start))
        .translate(output.galley_pos.to_vec2());
    let end = output
        .galley
        .pos_from_cursor(CCursor::new(range.end))
        .translate(output.galley_pos.to_vec2());
    editor_range_rect(output.response.rect, start, end)
}

fn editor_range_rect(editor: Rect, start: Rect, end: Rect) -> Rect {
    let same_row = (start.top() - end.top()).abs() <= 0.5;
    let rect = if same_row {
        Rect::from_min_max(
            start.left_top(),
            Pos2::new(end.left().max(start.left() + 1.0), start.bottom()),
        )
    } else {
        // Multiline literals are unusual, but keeping the entire intervening
        // row width hoverable is less surprising than two disconnected slivers.
        Rect::from_min_max(
            Pos2::new(editor.left(), start.top()),
            Pos2::new(editor.right(), end.bottom().max(start.bottom())),
        )
    };
    rect.intersect(editor)
}

fn paint_line_diagnostics(
    ui: &mut egui::Ui,
    output: &egui::text_edit::TextEditOutput,
    viewport: Rect,
    diagnostics: &[LineDiagnostic],
    line_rows: &[Range<usize>],
    slots: Vec<egui::layers::ShapeIdx>,
    source: (DocumentKey, u64, u64),
) -> Option<DiagnosticTooltipOverlay> {
    let painter = ui.painter();
    let mut hovered_diagnostic = None;
    for (diagnostic, slot) in diagnostics.iter().zip(slots) {
        let Some(rows) = line_rows.get(diagnostic.line.saturating_sub(1)) else {
            continue;
        };
        if output.galley.rows[rows.start].size.y == 0.0 {
            continue;
        }
        let color = diagnostic_color(diagnostic.severity, ui.ctx());
        let mut background = Vec::new();
        let mut hover_rect = Rect::NOTHING;
        for row in &output.galley.rows[rows.clone()] {
            let row_rect = row.rect().translate(output.galley_pos.to_vec2());
            let line_rect = editor_surface::line_background_rect(viewport, row_rect);
            if !line_rect.is_positive() {
                continue;
            }
            hover_rect = hover_rect.union(line_rect);
            background.push(egui::Shape::rect_filled(
                line_rect,
                0.0,
                color.gamma_multiply(METRICS.editor.diagnostic_background_opacity),
            ));
        }
        painter.set(slot, egui::Shape::Vec(background));

        let Some(row) = output.galley.rows.get(rows.end.saturating_sub(1)) else {
            continue;
        };
        let row_rect = row.rect().translate(output.galley_pos.to_vec2());
        let text = format!("  {}", diagnostic.summary);
        let galley = painter.layout_no_wrap(text, theme::annotation_font(), color);
        let annotation_pos = Pos2::new(
            output.galley_pos.x + row.rect().right() + METRICS.editor.annotation_gap,
            row_rect.top(),
        );
        let annotation_rect = Rect::from_min_size(annotation_pos, galley.size());
        hover_rect = hover_rect.union(annotation_rect);
        painter.galley(annotation_pos, galley, color);
        let response = ui.interact(
            hover_rect,
            output.response.id.with(("diagnostic", diagnostic.line)),
            Sense::hover(),
        );
        if hover_opacity(&response, diagnostic_hover_timing_id(&response.ctx)).is_some()
            && hovered_diagnostic.is_none()
        {
            hovered_diagnostic = Some(DiagnosticTooltipOverlay {
                source,
                line: diagnostic.line,
                origin: hover_rect,
                anchor: Pos2::new(
                    output.response.rect.right() + METRICS.editor.tooltip_gap,
                    hover_rect.top(),
                ),
                severity: diagnostic.severity,
                detail: diagnostic.detail.clone(),
            });
        }
    }
    hovered_diagnostic
}

/// Visit only rows touching the vertical clip. Folded zero-height runs are
/// skipped with a binary search, including runs at either clip boundary.
/// Row tops and bottoms must be nondecreasing in source order.
fn visible_row_indices<T>(
    rows: &[T],
    mut bounds: impl FnMut(&T) -> Rect,
    top: f32,
    bottom: f32,
) -> impl Iterator<Item = usize> {
    let mut next = rows.partition_point(|row| bounds(row).bottom() < top);
    let end = rows.partition_point(|row| bounds(row).top() <= bottom);
    std::iter::from_fn(move || {
        while next < end {
            let index = next;
            let rect = bounds(&rows[index]);
            if rect.height() == 0.0 {
                // A collapsed block may contain thousands of rows at this y.
                // Their bottoms form one ordered prefix of the remaining rows.
                next += rows[index..end]
                    .partition_point(|row| bounds(row).bottom() <= rect.bottom())
                    .max(1);
            } else {
                next += 1;
                return Some(index);
            }
        }
        None
    })
}

fn paint_line_numbers(
    ui: &mut egui::Ui,
    output: &egui::text_edit::TextEditOutput,
    line_rows: &[Range<usize>],
    font: egui::FontId,
) {
    let painter = ui.painter();
    let gutter = editor_gutter_geometry(output.galley_pos.x);
    let separator = Stroke::new(
        METRICS.editor.line_number_separator_width,
        ui.visuals().widgets.noninteractive.bg_stroke.color,
    );
    painter.line_segment(
        [
            Pos2::new(gutter.separator_x, output.response.rect.top()),
            Pos2::new(gutter.separator_x, output.response.rect.bottom()),
        ],
        separator,
    );
    let color = ui.visuals().weak_text_color();
    let top = ui.clip_rect().top() - output.galley_pos.y;
    let bottom = ui.clip_rect().bottom() - output.galley_pos.y;
    for line in visible_row_indices(
        line_rows,
        |rows| output.galley.rows[rows.start].rect(),
        top,
        bottom,
    ) {
        let rows = &line_rows[line];
        let Some(row) = output.galley.rows.get(rows.start) else {
            continue;
        };
        let row_rect = row.rect().translate(output.galley_pos.to_vec2());
        if row.size.y == 0.0 || !ui.clip_rect().intersects(row_rect) {
            continue;
        }
        let number = painter.layout_no_wrap((line + 1).to_string(), font.clone(), color);
        painter.galley(
            line_number_position(gutter.line_number_right, row_rect.top(), row, &number),
            number,
            color,
        );
    }
}

pub(crate) fn line_number_position(
    right: f32,
    top: f32,
    source: &egui::epaint::text::PlacedRow,
    number: &egui::Galley,
) -> Pos2 {
    let number_baseline = number.rows[0].pos.y + number.rows[0].glyphs[0].pos.y;
    // Source rows can be taller because of fallback glyphs or line spacing.
    // Align baselines, not bounding boxes. Empty rows retain their own height.
    let baseline = source.glyphs.first().map_or_else(
        || (source.size.y - number.size().y).max(0.0) * 0.5 + number_baseline,
        |glyph| glyph.pos.y,
    );
    Pos2::new(right - number.size().x, top + baseline - number_baseline)
}

/// Fold regions follow source order. Query their visible projection through
/// the resident caret index, including when the body contains zero-height rows.
fn visible_fold_rows<'a>(
    output: &'a egui::text_edit::TextEditOutput,
    cursors: &'a editor_layout::CursorIndex,
    regions: &'a [crate::folding::FoldRegion],
    clip: Rect,
    position: impl Fn(&crate::folding::FoldRegion) -> usize + Copy + 'a,
) -> impl Iterator<Item = (&'a crate::folding::FoldRegion, Rect)> {
    let origin = output.galley_pos.to_vec2();
    let bounds = move |region: &crate::folding::FoldRegion| {
        let row = cursors
            .layout(&output.galley, CCursor::new(position(region)))
            .row;
        output
            .galley
            .rows
            .get(row)
            .map_or(Rect::NOTHING, |row| row.rect())
    };
    visible_row_indices(
        regions,
        bounds,
        clip.top() - origin.y,
        clip.bottom() - origin.y,
    )
    .filter_map(move |index| {
        let region = &regions[index];
        let rect = bounds(region).translate(origin);
        clip.intersects(rect).then_some((region, rect))
    })
}

fn paint_fold_controls(
    ui: &mut egui::Ui,
    output: &egui::text_edit::TextEditOutput,
    cursors: &editor_layout::CursorIndex,
    folding: &crate::folding::Folding,
    git_gutter: bool,
) -> Option<crate::folding::FoldRegion> {
    let left = output.response.rect.left()
        + if git_gutter {
            f32::from(crate::git::editor::GUTTER_WIDTH)
        } else {
            0.0
        };
    for (region, rect) in visible_fold_rows(
        output,
        cursors,
        &folding.regions,
        ui.clip_rect(),
        |region| region.header,
    ) {
        let hit = Rect::from_min_max(
            Pos2::new(left, rect.top()),
            Pos2::new(output.galley_pos.x - 1.0, rect.bottom()),
        );
        let collapsed = folding.is_collapsed(region.line);
        let response = ui.interact(
            hit,
            output.response.id.with(("fold", region.line)),
            Sense::click(),
        );
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        if region.line < 32 {
            crate::desktop_test::observe(&format!("fold.{}", region.line), &response);
        }
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                format!(
                    "{} line {}",
                    if collapsed { "Expand" } else { "Collapse" },
                    region.line + 1
                ),
            )
        });
        let center = Pos2::new(left + 4.0, rect.center().y);
        let points = if collapsed {
            vec![
                center + Vec2::new(-3.0, -5.0),
                center + Vec2::new(3.0, 0.0),
                center + Vec2::new(-3.0, 5.0),
            ]
        } else {
            vec![
                center + Vec2::new(-4.0, -3.0),
                center + Vec2::new(0.0, 3.0),
                center + Vec2::new(4.0, -3.0),
            ]
        };
        ui.painter().add(egui::Shape::convex_polygon(
            points,
            ui.visuals().text_color(),
            Stroke::NONE,
        ));
        if response.clicked() {
            return Some(region.clone());
        }
    }
    None
}

fn paint_fold_markers(
    ui: &mut egui::Ui,
    output: &egui::text_edit::TextEditOutput,
    cursors: &editor_layout::CursorIndex,
    folding: &crate::folding::Folding,
    marker: &Arc<egui::Galley>,
    marker_width: f32,
) -> Option<crate::folding::FoldRegion> {
    if !folding.has_collapsed_regions() {
        return None;
    }
    let visible = visible_fold_rows(
        output,
        cursors,
        &folding.regions,
        ui.clip_rect(),
        |region| region.hidden_chars.start.saturating_sub(1),
    );
    for (region, rect) in visible {
        if !folding.is_collapsed(region.line) {
            continue;
        }
        let hit = Rect::from_min_max(
            Pos2::new(rect.right() - marker_width, rect.top()),
            rect.right_bottom(),
        );
        let response = ui.interact(
            hit,
            output.response.id.with(("fold-marker", region.line)),
            Sense::click(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                format!("Expand folded line {}", region.line + 1),
            )
        });
        ui.painter().galley(
            hit.left_top() + Vec2::new(4.0, 0.0),
            Arc::clone(marker),
            ui.visuals().text_color(),
        );
        if response.clicked() {
            return Some(region.clone());
        }
    }
    None
}

#[cfg(test)]
fn logical_line_count(source: &str) -> usize {
    source.bytes().filter(|byte| *byte == b'\n').count() + 1
}

fn editor_gutter_width(line_number_width: Option<f32>, git_gutter: bool) -> i8 {
    let git_width = if git_gutter {
        crate::git::editor::GUTTER_WIDTH
    } else {
        0
    };
    let maximum_number_width = i8::MAX - crate::git::editor::GUTTER_WIDTH;
    let number_width = line_number_width.map_or(METRICS.editor.gutter_disabled_width, |width| {
        let width = if width.is_finite() {
            width.max(0.0)
        } else {
            0.0
        };
        (width + METRICS.editor.fold_lane_width + METRICS.editor.line_number_right_gap)
            .ceil()
            .min(f32::from(maximum_number_width)) as i8
    });
    number_width + git_width
}

fn line_number_column_width(ui: &egui::Ui, line_count: usize, font: &egui::FontId) -> f32 {
    // Also works with user-selected proportional code fonts. Ten cached glyph
    // metrics, no string allocation or document-sized layout.
    let digit_width = ui.fonts_mut(|fonts| {
        ('0'..='9')
            .map(|digit| fonts.glyph_width(font, digit))
            .fold(0.0, f32::max)
    });
    digit_width * (line_count.max(1).ilog10() + 1) as f32
}

fn logical_line_row_ranges(rows: &[egui::epaint::text::PlacedRow]) -> Vec<Range<usize>> {
    logical_line_row_ranges_from_breaks(rows.iter().map(|row| row.ends_with_newline))
}

fn logical_line_row_ranges_from_breaks(
    breaks: impl IntoIterator<Item = bool>,
) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    let mut count = 0;
    for ends_with_newline in breaks {
        count += 1;
        if ends_with_newline {
            ranges.push(start..count);
            start = count;
        }
    }
    if start < count {
        ranges.push(start..count);
    }
    ranges
}

/// Build a compact logical-line index over the laid-out editor rows.
///
/// Character counts include an implicit newline where the galley row ends a
/// source line. Each anchor is the final character before that newline, so a
/// scope beginning on a line is visible to the parser as soon as the line
/// reaches its sticky boundary. Wrapped logical lines retain the top of their
/// first visual row.
fn sticky_context_scroll_lines(
    logical_lines: &[Range<usize>],
    mut visual_row_top: impl FnMut(usize) -> Option<f32>,
    mut visual_row_char_count: impl FnMut(usize) -> Option<usize>,
    mut visual_row_ends_with_newline: impl FnMut(usize) -> Option<bool>,
) -> Option<Vec<StickyContextScrollLine>> {
    let mut lines = Vec::with_capacity(logical_lines.len());
    let mut line_start = 0usize;
    for visual_rows in logical_lines {
        let top = visual_row_top(visual_rows.start)?;
        let line_char_count = visual_rows.clone().try_fold(0usize, |count, row| {
            visual_row_char_count(row).map(|row_count| count + row_count)
        })?;
        let newline_chars = usize::from(visual_row_ends_with_newline(
            visual_rows.end.checked_sub(1)?,
        )?);
        lines.push(StickyContextScrollLine {
            top,
            anchor: line_start + line_char_count.saturating_sub(newline_chars + 1),
        });
        line_start += line_char_count;
    }
    Some(lines)
}

/// Return the representative source character for the last logical line whose
/// first visual row has reached the requested sticky boundary.
fn sticky_context_scroll_anchor(lines: &[StickyContextScrollLine], boundary: f32) -> Option<usize> {
    let index = lines
        .partition_point(|line| line.top <= boundary)
        .checked_sub(1)?;
    Some(lines.get(index)?.anchor)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FileDropTarget {
    Editor,
    Folder(PathBuf),
}

struct PendingFileDrop {
    workspace: PathBuf,
    target: FileDropTarget,
    paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
struct RememberedFileDropTarget {
    target: FileDropTarget,
    seen: f64,
}

fn file_drop_pointer(context: &egui::Context) -> Option<Pos2> {
    let id = viewport_scoped_id(context, "native-file-drag-pointer");
    context
        .data(|data| data.get_temp::<Pos2>(id))
        .or_else(|| context.pointer_latest_pos())
}

fn offer_file_drop_target(ui: &egui::Ui, rect: Rect, target: FileDropTarget) {
    if file_drop_target_contains_pointer(ui, rect) {
        let id = viewport_scoped_id(ui.ctx(), "file-drop-target");
        let (hovering, now) = ui.input(|input| (!input.raw.hovered_files.is_empty(), input.time));
        ui.ctx().data_mut(|data| {
            data.insert_temp(id, target.clone());
            // macOS can deliver the final DroppedFile event after the
            // temporary per-frame target has been cleared and without a new
            // pointer position. Remember the target while the pointer is over
            // it, then consume it when the drop arrives.
            if hovering {
                data.insert_temp(id, RememberedFileDropTarget { target, seen: now });
            }
        });
    }
}

fn file_drop_target_contains_pointer(ui: &egui::Ui, rect: Rect) -> bool {
    file_drop_pointer(ui.ctx()).is_some_and(|pos| rect.intersect(ui.clip_rect()).contains(pos))
}

fn file_drag_hovered_over(context: &egui::Context, rect: Rect) -> bool {
    context.input(|input| !input.raw.hovered_files.is_empty())
        && file_drop_pointer(context).is_some_and(|pos| rect.contains(pos))
}

fn offer_folder_row_drop(ui: &egui::Ui, row: Rect, directory: &Path) {
    let rect = Rect::from_min_max(
        Pos2::new(ui.clip_rect().left(), row.top()),
        Pos2::new(ui.clip_rect().right(), row.bottom()),
    );
    offer_file_drop_target(ui, rect, FileDropTarget::Folder(directory.to_path_buf()));
}

fn clipped_panel_content_ui(ui: &mut egui::Ui, id_salt: &'static str) -> egui::Ui {
    let viewport = ui.available_rect_before_wrap();
    let clip_rect = ui.clip_rect().intersect(viewport);
    ui.allocate_rect(viewport, Sense::hover());
    let mut content = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id_salt)
            .max_rect(viewport)
            .layout(Layout::top_down(Align::Min)),
    );
    content.set_clip_rect(clip_rect);
    content
}

fn preview_background(ui: &egui::Ui) -> Color32 {
    ui.visuals().panel_fill
}

fn native_preview_content_rect(
    available: Rect,
    clip: Rect,
    left_grip: bool,
    bottom_grip: bool,
) -> Rect {
    let mut content = available;
    // Native child views paint above egui, so leave room for the half of each
    // border grip that extends into this pane. Layout and hit areas stay put.
    if left_grip {
        content.min.x = (content.min.x + 4.0).min(content.max.x);
    }
    if bottom_grip {
        content.max.y = (content.max.y - 4.0).max(content.min.y);
    }
    content.intersect(clip)
}

fn trace_native_preview_bounds(
    context: &egui::Context,
    available: Rect,
    clip: Rect,
    egui_rect: Rect,
    native_rect: NativeRect,
) {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    if !*ENABLED.get_or_init(|| std::env::var_os("TIPTOPTYP_UI_TRACE").is_some()) {
        return;
    }

    let (viewport, egui_pixels_per_point, native_pixels_per_point) = context.input(|input| {
        (
            input.viewport_rect(),
            input.pixels_per_point,
            input.viewport().native_pixels_per_point,
        )
    });
    let native_pixels_per_point = native_pixels_per_point.unwrap_or(egui_pixels_per_point);
    let zoom = egui_pixels_per_point / native_pixels_per_point;
    eprintln!(
        "ui.preview.bounds available={} clip={} egui={} native={} viewport={} zoom={zoom:.3} egui_ppp={egui_pixels_per_point:.3} native_ppp={native_pixels_per_point:.3}",
        format_rect(available),
        format_rect(clip),
        format_rect(egui_rect),
        format_rect(Rect::from_min_max(
            Pos2::new(native_rect.left(), native_rect.top()),
            Pos2::new(native_rect.right(), native_rect.bottom())
        )),
        format_rect(viewport),
    );
}

fn format_rect(rect: Rect) -> String {
    format!(
        "({:.1},{:.1})-({:.1},{:.1})",
        rect.left(),
        rect.top(),
        rect.right(),
        rect.bottom()
    )
}

fn egui_rect_to_native(context: &egui::Context, rect: Rect) -> Option<NativeRect> {
    let (viewport, egui_pixels_per_point, native_pixels_per_point) = context.input(|input| {
        (
            input.viewport_rect(),
            input.pixels_per_point,
            input.viewport().native_pixels_per_point,
        )
    });
    let scale = (egui_pixels_per_point / native_pixels_per_point.unwrap_or(egui_pixels_per_point))
        .max(0.01);
    scale_rect_from_egui_to_native(rect, viewport, scale)
}

fn scale_rect_from_egui_to_native(rect: Rect, viewport: Rect, scale: f32) -> Option<NativeRect> {
    ViewportTransform::new([viewport.min.x, viewport.min.y], scale)?.to_native(EguiRect::new(
        [rect.min.x, rect.min.y],
        [rect.max.x, rect.max.y],
    )?)
}

fn show_preview_transition(ui: &mut egui::Ui, paused: bool, spinning: bool) {
    show_centered_preview_message(
        ui,
        if paused {
            "Preview paused"
        } else {
            "Building preview…"
        },
        spinning && !paused,
    );
}

fn preview_message_rects(
    bounds: Rect,
    text_size: Vec2,
    spinner_size: f32,
    gap: f32,
) -> (Rect, Rect) {
    let gap = if spinner_size > 0.0 { gap } else { 0.0 };
    let size = Vec2::new(
        spinner_size + gap + text_size.x,
        spinner_size.max(text_size.y),
    );
    let group = egui::Align2::CENTER_CENTER.align_size_within_rect(size, bounds);
    let spinner = Rect::from_center_size(
        Pos2::new(group.left() + spinner_size * 0.5, group.center().y),
        Vec2::splat(spinner_size),
    );
    let text = Rect::from_center_size(
        Pos2::new(group.right() - text_size.x * 0.5, group.center().y),
        text_size,
    );
    (spinner, text)
}

fn show_centered_preview_message(ui: &mut egui::Ui, message: &str, spinning: bool) {
    let rect = ui.available_rect_before_wrap();
    ui.allocate_rect(rect, Sense::hover());
    ui.painter().rect_filled(rect, 0.0, preview_background(ui));
    let spinner_size = if spinning {
        ui.spacing().interact_size.y
    } else {
        0.0
    };
    let gap = if spinning {
        ui.spacing().item_spacing.x
    } else {
        0.0
    };
    let text = ui.painter().layout(
        message.to_owned(),
        theme::supporting_font(),
        ui.visuals().weak_text_color(),
        (rect.width() - spinner_size - gap).max(1.0),
    );
    let (spinner_rect, text_rect) = preview_message_rects(rect, text.size(), spinner_size, gap);
    if spinning {
        ui.put(spinner_rect, |ui: &mut egui::Ui| {
            icons::compile_spinner(ui, spinner_size)
        });
    }
    ui.put(text_rect, egui::Label::new(text));
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn same_web_origin(base: &str, candidate: &str) -> bool {
    let (Ok(base), Ok(candidate)) = (url::Url::parse(base), url::Url::parse(candidate)) else {
        return false;
    };
    base.scheme() == candidate.scheme()
        && base.host_str() == candidate.host_str()
        && base.port_or_known_default() == candidate.port_or_known_default()
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn preview_navigation_action(
    context: &PreviewNavigationContext,
    candidate: &str,
) -> PreviewNavigationAction {
    if candidate == "about:blank" {
        return PreviewNavigationAction::Embed;
    }
    if same_web_origin(&context.base_url, candidate) {
        return preview_document_file_url(
            candidate,
            &context.project_root,
            context.source_dir.as_deref(),
        )
        .map_or(
            PreviewNavigationAction::Embed,
            PreviewNavigationAction::Dispatch,
        );
    }
    PreviewNavigationAction::Dispatch(candidate.to_owned())
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn preview_new_window_target(
    context: &PreviewNavigationContext,
    candidate: &str,
) -> Option<String> {
    match preview_navigation_action(context, candidate) {
        PreviewNavigationAction::Dispatch(target) => Some(target),
        PreviewNavigationAction::Embed => None,
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn preview_document_file_url(
    candidate: &str,
    project_root: &Path,
    source_dir: Option<&Path>,
) -> Option<String> {
    let candidate_url = url::Url::parse(candidate).ok()?;
    let decoded_path = percent_decode_url_path(candidate_url.path())?;
    let relative = Path::new(decoded_path.trim_start_matches('/'));
    if relative.components().any(|component| {
        matches!(
            component,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        )
    }) {
        return None;
    }
    let filename = relative.file_name().map(PathBuf::from);
    let mut candidates = vec![project_root.join(relative)];
    if let Some(source_dir) = source_dir {
        candidates.push(source_dir.join(relative));
        if let Some(filename) = filename {
            candidates.push(source_dir.join(filename));
        }
    }
    let canonical_root = project_root
        .canonicalize()
        .unwrap_or_else(|_| project_root.to_path_buf());
    let path = candidates.into_iter().find_map(|path| {
        let path = path.canonicalize().ok()?;
        (path.is_file()
            && path.starts_with(&canonical_root)
            && crate::document::supports_path(&path))
        .then_some(path)
    })?;
    let mut file_url = url::Url::from_file_path(path).ok()?;
    file_url.set_query(candidate_url.query());
    file_url.set_fragment(candidate_url.fragment());
    Some(file_url.into())
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn percent_decode_url_path(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = *bytes.get(index + 1)?;
            let low = *bytes.get(index + 2)?;
            decoded.push(hex_digit(high)? << 4 | hex_digit(low)?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn pdf_page_from_url(url: &url::Url) -> Option<usize> {
    let from_query = url
        .query_pairs()
        .find(|(key, _)| key.eq_ignore_ascii_case("page"))
        .and_then(|(_, value)| value.parse::<usize>().ok());
    let from_fragment = url.fragment().and_then(|fragment| {
        let value = fragment
            .strip_prefix("page=")
            .or_else(|| fragment.strip_prefix("page"))
            .unwrap_or(fragment)
            .trim_start_matches(['=', ':']);
        value.parse::<usize>().ok()
    });
    from_query
        .or(from_fragment)
        .map(|page| page.saturating_sub(1))
}

fn internal_pdf_page_target(target: &str) -> Option<usize> {
    target
        .strip_prefix("#page=")
        .or_else(|| target.strip_prefix("#page"))
        .and_then(|page| page.trim_start_matches(['=', ':']).parse::<usize>().ok())
        .map(|page| page.saturating_sub(1))
}

fn source_position_from_url(url: &url::Url) -> Option<(usize, usize)> {
    let mut line = None;
    let mut column = 1;
    for (key, value) in url.query_pairs() {
        if key.eq_ignore_ascii_case("line") {
            line = Some(value.parse::<usize>().ok()?);
        } else if key.eq_ignore_ascii_case("column") {
            column = value.parse::<usize>().ok()?;
        }
    }
    if line.is_none()
        && let Some(fragment) = url.fragment()
    {
        let fragment = fragment
            .strip_prefix("line=")
            .or_else(|| fragment.strip_prefix("line"))
            .or_else(|| fragment.strip_prefix('L'))
            .unwrap_or(fragment)
            .trim_start_matches(['=', ':']);
        let mut parts = fragment.split([':', ',']);
        line = Some(parts.next()?.parse::<usize>().ok()?);
        if let Some(value) = parts.next() {
            column = value.parse::<usize>().ok()?;
        }
        if parts.next().is_some() {
            return None;
        }
    }
    line.filter(|line| *line > 0 && column > 0)
        .map(|line| (line, column))
}

fn char_index_at_line_column(source: &str, line: usize, column: usize) -> usize {
    let target_line = line.saturating_sub(1);
    let target_column = column.saturating_sub(1);
    let mut absolute = 0;
    for (index, segment) in source.split_inclusive('\n').enumerate() {
        if index == target_line {
            let line = segment.strip_suffix('\n').unwrap_or(segment);
            return absolute + line.chars().count().min(target_column);
        }
        absolute += segment.chars().count();
    }
    source.chars().count()
}

fn open_in_system_browser(target: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(target).spawn();
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("rundll32.exe")
        .arg("url.dll,FileProtocolHandler")
        .arg(target)
        .spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let result = std::process::Command::new("xdg-open").arg(target).spawn();
    let child = result
        .map_err(|error| format!("Could not open the link in the system browser: {error}"))?;
    let status = crate::process::wait(child, Duration::from_secs(15), || Ok(()))
        .map_err(|error| format!("Browser launcher failed: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Browser launcher exited with {status}"))
    }
}

fn external_link_opened_notice(target: &str) -> Notice {
    Notice {
        message: format!("Opened {target} in the system browser"),
        kind: NoticeKind::Success,
    }
}

fn diagnostic_color(severity: DiagnosticSeverity, context: &egui::Context) -> Color32 {
    match severity {
        DiagnosticSeverity::Error => error_color(context),
        DiagnosticSeverity::Warning => warning_color(context),
        DiagnosticSeverity::Help | DiagnosticSeverity::Note => info_color(context),
        DiagnosticSeverity::Unknown => neutral_color(context),
    }
}

fn error_color(context: &egui::Context) -> Color32 {
    theme::palette(context).error
}

fn warning_color(context: &egui::Context) -> Color32 {
    theme::palette(context).warning
}

fn info_color(context: &egui::Context) -> Color32 {
    theme::palette(context).info
}

fn success_color(context: &egui::Context) -> Color32 {
    theme::palette(context).success
}

fn neutral_color(context: &egui::Context) -> Color32 {
    theme::palette(context).neutral
}

fn notice_color(kind: NoticeKind, context: &egui::Context) -> Color32 {
    match kind {
        NoticeKind::Info => info_color(context),
        NoticeKind::Success => success_color(context),
        NoticeKind::Error => error_color(context),
    }
}

fn apply_ui_scale(context: &egui::Context, percent: u16) {
    context.set_zoom_factor(ui_scale_factor(percent));
}

fn ui_scale_factor(percent: u16) -> f32 {
    f32::from(percent.clamp(75, 150)) / f32::from(DEFAULT_UI_SCALE_PERCENT)
}

fn preview_timing_label(kind: DocumentKind, elapsed: Duration) -> Option<String> {
    (kind.is_typst() && !elapsed.is_zero()).then(|| format!("{} ms", elapsed.as_millis().max(1)))
}

fn completed_action_label(action: &str, name: &str, elapsed: Duration) -> String {
    format!("{action} {name} in {} ms", elapsed.as_millis().max(1))
}

fn tinymist_status_matches_entry(reported: &str, entry: &Path, root: &Path) -> bool {
    if reported.is_empty() {
        return false;
    }
    let reported = reported.replace('\\', "/");
    reported == entry.to_string_lossy().replace('\\', "/")
        || entry.strip_prefix(root).ok().is_some_and(|relative| {
            reported == format!("/{}", relative.to_string_lossy().replace('\\', "/"))
        })
}

fn app_popup_blocked_by_root_overlay(
    has_modal: bool,
    typst_overrides_visible: bool,
    workspace_chooser_visible: bool,
    has_rename_dialog: bool,
) -> bool {
    has_modal || typst_overrides_visible || workspace_chooser_visible || has_rename_dialog
}

fn current_timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    utc_timestamp_from_unix_seconds(seconds)
}

fn utc_timestamp_from_unix_seconds(seconds: u64) -> String {
    let day = 24 * 60 * 60;
    let seconds = seconds % day;
    format!(
        "{:02}:{:02}:{:02}Z",
        seconds / 3600,
        (seconds / 60) % 60,
        seconds % 60
    )
}

fn non_preview_fallback_details_for(
    settings: &AppSettings,
    system_theme: Option<egui::Theme>,
    typst: &ToolResolution,
    tinymist: &ToolResolution,
) -> Vec<String> {
    let mut details = Vec::new();
    if let Some(reason) = settings.interface_theme.fallback_reason(system_theme) {
        details.push(format!("Appearance: {reason}"));
    }
    if let Some(reason) = &typst.fallback_reason {
        details.push(format!("Typst: {reason}"));
    }
    if let Some(reason) = &tinymist.fallback_reason {
        details.push(format!("Tinymist: {reason}"));
    }
    details
}

fn tinymist_diagnostic(diagnostic: LspDiagnostic, source: DiagnosticSource) -> Diagnostic {
    let severity = match diagnostic.severity {
        Some(LspDiagnosticSeverity::Error) => DiagnosticSeverity::Error,
        Some(LspDiagnosticSeverity::Warning) => DiagnosticSeverity::Warning,
        Some(LspDiagnosticSeverity::Information) => DiagnosticSeverity::Note,
        Some(LspDiagnosticSeverity::Hint) => DiagnosticSeverity::Help,
        Some(LspDiagnosticSeverity::Other(_)) | None => DiagnosticSeverity::Unknown,
    };
    let mut details = Vec::new();
    let provider = diagnostic.source;
    if let Some(code) = diagnostic.code {
        details.push(format!("code: {code}"));
    }
    Diagnostic {
        correction: None,
        provider,
        severity,
        source,
        location: Some(DiagnosticLocation {
            line: diagnostic.range.start.line.get() as usize + 1,
            column: diagnostic.range.start.character.get() as usize + 1,
        }),
        message: diagnostic.message,
        details,
    }
}

fn diagnostic_code(diagnostic: &Diagnostic) -> Option<String> {
    if let Some(rule) = diagnostic
        .correction
        .as_ref()
        .and_then(|correction| correction.rule.as_ref())
    {
        return Some(rule.clone());
    }
    diagnostic.details.iter().find_map(|detail| {
        let (label, value) = detail.split_once(':')?;
        label
            .trim()
            .eq_ignore_ascii_case("code")
            .then(|| value.trim().to_owned())
    })
}

fn revision_as_i32(revision: u64) -> i32 {
    revision.min(i32::MAX as u64) as i32
}

fn problem_severity_glyph(severity: DiagnosticSeverity) -> &'static str {
    match severity {
        DiagnosticSeverity::Error => "×",
        DiagnosticSeverity::Warning => "△",
        DiagnosticSeverity::Note => "i",
        DiagnosticSeverity::Help => "?",
        DiagnosticSeverity::Unknown => "·",
    }
}

fn problem_is_detail(detail: &str) -> bool {
    !detail
        .split_once(':')
        .is_some_and(|(label, _)| label.trim().eq_ignore_ascii_case("code"))
}

fn problem_text_widths(available: f32, provider: f32, details: bool, gap: f32) -> (f32, f32) {
    let available = (available - if details { 18.0 + gap } else { 0.0 }).max(0.0);
    let provider = provider.min(available * 0.38).max(0.0);
    let message = (available - provider - if provider > 0.0 { gap } else { 0.0 }).max(0.0);
    (message, provider)
}

fn approximate_char_capacity(width: f32, font_size: f32) -> usize {
    (width.max(0.0) / (font_size * METRICS.text.approximate_character_ratio).max(1.0)).floor()
        as usize
}

fn tail_elide(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    if max_chars == 0 {
        return String::new();
    }
    if max_chars == 1 {
        return "…".to_owned();
    }

    let tail_start = text
        .char_indices()
        .rev()
        .nth(max_chars - 2)
        .map_or(0, |(index, _)| index);
    let tail = &text[tail_start..];
    let mut compact = String::with_capacity('…'.len_utf8() + tail.len());
    compact.push('…');
    compact.push_str(tail);
    compact
}

fn same_path(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    match (left.canonicalize(), right.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

fn reset_untitled_buffer(
    document: &mut DocumentSession,
    autosave_deadline: &mut Option<Instant>,
    kind: DocumentKind,
) {
    document.replace_untitled_kind(kind);
    *autosave_deadline = None;
}

fn source_editor_id(context: &egui::Context) -> egui::Id {
    viewport_scoped_id(context, "tiptoptyp-source-editor")
}

fn reset_source_widget_undo(state: &mut egui::text_edit::TextEditState) {
    use egui::util::undoer::{Settings, Undoer};
    // Source commands use the document's bounded branching history. Limit
    // egui's separate whole-buffer snapshots without clearing it every frame.
    state.set_undoer(Undoer::with_settings(Settings {
        max_undos: 1,
        ..Settings::default()
    }));
}

pub(crate) fn clear_source_viewport_cache(context: &egui::Context) {
    let editor = source_editor_id(context);
    context.data_mut(|data| {
        data.remove::<egui::text_edit::TextEditState>(editor);
        data.remove::<editor_scroll::Snapshot>(editor.with("resize-anchor"));
        data.remove::<editor_scroll::CompactSnapshot>(editor.with("resize-anchor"));
    });
    tex_inline_hints::clear_viewport_cache(context);
}

fn owned_input_viewports(current: egui::ViewportId) -> [egui::ViewportId; 28] {
    use crate::child_view::child_viewport_id;
    [
        child_viewport_id(current, find_bar::VIEWPORT_SALT),
        child_viewport_id(current, preview_controls::SALT),
        child_viewport_id(
            child_viewport_id(current, "preview-window"),
            preview_controls::SALT,
        ),
        child_viewport_id(current, "preview-window"),
        child_viewport_id(current, "tiptoptyp-packages"),
        child_viewport_id(current, "tiptoptyp-table-editor"),
        child_viewport_id(current, latexdiff::SALT),
        child_viewport_id(current, tex_documentation::SALT),
        child_viewport_id(current, citation::SALT),
        child_viewport_id(current, git_setup::SALT),
        child_viewport_id(current, window_theme::SALT),
        child_viewport_id(current, overleaf::SALT),
        child_viewport_id(current, liquid::SALT),
        child_viewport_id(current, diagnostic_fix::SALT),
        child_viewport_id(current, tex_refactor::SALT),
        child_viewport_id(current, "tiptoptyp-rename-overlay"),
        child_viewport_id(current, "tiptoptyp-overleaf-file-overlay"),
        child_viewport_id(current, "tiptoptyp-workspace-chooser"),
        child_viewport_id(current, "tiptoptyp-modal-overlay"),
        child_viewport_id(current, "tiptoptyp-settings"),
        child_viewport_id(current, snippet_window::SALT),
        child_viewport_id(current, "tiptoptyp-shortcuts"),
        child_viewport_id(current, "tiptoptyp-typst-overrides"),
        child_viewport_id(current, "asset-hover-overlay"),
        child_viewport_id(current, "tiptoptyp-popup-overlay"),
        child_viewport_id(
            child_viewport_id(current, "preview-window"),
            "tiptoptyp-popup-overlay",
        ),
        child_viewport_id(current, "diagnostic-tooltip-overlay"),
        current,
    ]
}

pub(crate) fn snippet_editor_owns_native_command(
    context: &egui::Context,
    command: AppCommand,
) -> bool {
    let viewport = scoped_child_viewport_id(context, snippet_window::SALT);
    snippet_window::accepts_native_command(command)
        && context.input(|input| {
            input
                .raw
                .viewports
                .get(&viewport)
                .is_some_and(|info| info.focused == Some(true) && info.visible() != Some(false))
        })
}

pub(crate) fn owns_focused_input_viewport(context: &egui::Context) -> bool {
    owner_has_focused_viewport(context, context.viewport_id(), true)
}

pub(crate) fn owner_has_focused_viewport(
    context: &egui::Context,
    owner: egui::ViewportId,
    owner_visible: bool,
) -> bool {
    let owned = owned_input_viewports(owner);
    context.input(|input| {
        owned.into_iter().any(|viewport| {
            (owner_visible || viewport != owner)
                && input
                    .raw
                    .viewports
                    .get(&viewport)
                    .is_some_and(|info| info.focused == Some(true) && info.visible() != Some(false))
        })
    })
}

fn focused_input_viewport(context: &egui::Context) -> egui::ViewportId {
    let current = context.viewport_id();
    // Only consider this document window and its own overlays. Every
    // `EditorApp` is rendered once per pass, so scanning all focused viewports
    // would let the primary editor steal shortcuts typed into a secondary
    // document before that document's callback runs.
    let owned = owned_input_viewports(current);
    context.input(|input| {
        owned
            .into_iter()
            .find(|viewport| {
                input
                    .raw
                    .viewports
                    .get(viewport)
                    .is_some_and(|info| info.focused == Some(true))
            })
            .unwrap_or(current)
    })
}

fn clipboard_semantic_kind(event: &egui::Event) -> Option<ClipboardSemanticKind> {
    match event {
        egui::Event::Cut => Some(ClipboardSemanticKind::Cut),
        egui::Event::Copy => Some(ClipboardSemanticKind::Copy),
        egui::Event::Paste(_) => Some(ClipboardSemanticKind::Paste),
        _ => None,
    }
}

/// egui-winit translates the platform's conventional clipboard chords into
/// semantic events before the app sees them. Recover the physical chord so a
/// disabled or rebound shortcut cannot leak through to `TextEdit`'s built-in
/// behavior. A semantic paste produced by our own `RequestPaste` is admitted
/// exactly once without being mistaken for a physical Primary+V press.
fn normalize_text_edit_shortcut_events(
    input: &mut egui::InputState,
    shortcuts: &ShortcutBindings,
    allow_requested_paste: bool,
) -> bool {
    let mut modifiers = input.modifiers;
    let mut requested_paste_admitted = false;
    let mut normalized = Vec::with_capacity(input.events.len());
    for event in std::mem::take(&mut input.events) {
        if let egui::Event::ModifiersChanged(changed) = event {
            modifiers = changed;
            normalized.push(event);
            continue;
        }
        let Some(kind) = clipboard_semantic_kind(&event) else {
            normalized.push(event);
            continue;
        };
        if kind == ClipboardSemanticKind::Paste
            && allow_requested_paste
            && !requested_paste_admitted
        {
            requested_paste_admitted = true;
            normalized.push(event);
            continue;
        }

        match shortcuts.action_for_key_event(kind.key(), modifiers) {
            Some(action) if action == kind.action() => normalized.push(event),
            Some(_) => normalized.push(egui::Event::Key {
                key: kind.key(),
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }),
            None => {}
        }
    }
    input.events = normalized;
    requested_paste_admitted
}

fn take_shortcut_capture_event(input: &mut egui::InputState) -> Option<(egui::Key, Modifiers)> {
    let mut modifiers = input.modifiers;
    for index in 0..input.events.len() {
        match &input.events[index] {
            egui::Event::ModifiersChanged(changed) => modifiers = *changed,
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                let result = (*key, *modifiers);
                input.events.remove(index);
                if matches!(input.events.get(index), Some(egui::Event::Text(_))) {
                    input.events.remove(index);
                }
                return Some(result);
            }
            event => {
                if let Some(kind) = clipboard_semantic_kind(event) {
                    input.events.remove(index);
                    return Some((kind.key(), modifiers));
                }
            }
        }
    }
    None
}

fn remove_unhandled_text_edit_builtin_events(input: &mut egui::InputState) {
    input.events.retain(|event| {
        !matches!(
            event,
            egui::Event::Key {
                key: egui::Key::A | egui::Key::Y | egui::Key::Z,
                pressed: true,
                modifiers,
                ..
            } if modifiers.command
        )
    });
}

/// Translate a focused root field's physical edit chords in place. The
/// document dispatcher must not consume and re-inject these after later Text.
fn is_widget_edit_action(action: ShortcutAction) -> bool {
    matches!(
        action,
        ShortcutAction::Cut
            | ShortcutAction::Copy
            | ShortcutAction::Paste
            | ShortcutAction::Undo
            | ShortcutAction::Redo
            | ShortcutAction::SelectAll
    )
}

fn handle_window_management_shortcuts(
    context: &egui::Context,
    viewport: egui::ViewportId,
    shortcuts: &ShortcutBindings,
) {
    let management_target = crate::window_host::management_target(context, viewport);
    if shortcuts
        .egui(ShortcutAction::Minimize)
        .is_some_and(|shortcut| {
            context.input_mut_for(viewport, |input| input.consume_shortcut(&shortcut))
        })
    {
        context.send_viewport_cmd_to(management_target, egui::ViewportCommand::Minimized(true));
    }
    if shortcuts
        .egui(ShortcutAction::ToggleFullscreen)
        .is_some_and(|shortcut| {
            context.input_mut_for(viewport, |input| input.consume_shortcut(&shortcut))
        })
    {
        let fullscreen = context
            .input_for(management_target, |input| input.viewport().fullscreen)
            .unwrap_or(false);
        context.send_viewport_cmd_to(
            management_target,
            egui::ViewportCommand::Fullscreen(!fullscreen),
        );
    }
}

fn is_child_widget_viewport(context: &egui::Context, viewport: egui::ViewportId) -> bool {
    viewport != context.viewport_id()
        && (viewport == scoped_child_viewport_id(context, find_bar::VIEWPORT_SALT)
            || viewport == scoped_child_viewport_id(context, preview_controls::SALT)
            || viewport == scoped_child_viewport_id(context, "tiptoptyp-table-editor")
            || viewport == scoped_child_viewport_id(context, "tiptoptyp-rename-overlay")
            || viewport == scoped_child_viewport_id(context, latexdiff::SALT)
            || viewport == scoped_child_viewport_id(context, tex_documentation::SALT)
            || viewport == scoped_child_viewport_id(context, tex_refactor::SALT)
            || viewport == scoped_child_viewport_id(context, citation::SALT)
            || viewport == scoped_child_viewport_id(context, git_setup::SALT)
            || viewport == scoped_child_viewport_id(context, overleaf::SALT)
            || viewport == scoped_child_viewport_id(context, workspace_creation::SALT)
            || viewport
                == crate::child_view::child_viewport_id(
                    scoped_child_viewport_id(context, "preview-window"),
                    preview_controls::SALT,
                ))
}

pub(super) struct ChildWidgetEdits {
    pub(super) paste_requested: bool,
    pub(super) requested_paste_admitted: bool,
    _events: crate::child_view::OwnedEditEvents,
}

pub(super) fn prepare_child_widget_edit_events(
    context: &egui::Context,
    shortcuts: &ShortcutBindings,
    allow_requested_paste: bool,
) -> ChildWidgetEdits {
    let mut owned = Vec::new();
    let mut deferred = Vec::new();
    let (requested_paste_admitted, paste_requested) = context.input_mut(|input| {
        let admitted = normalize_text_edit_shortcut_events(input, shortcuts, allow_requested_paste);
        let paste =
            normalize_widget_edit_events(input, shortcuts, Some((&mut owned, &mut deferred)));
        (admitted, paste)
    });
    ChildWidgetEdits {
        paste_requested,
        requested_paste_admitted,
        _events: crate::child_view::OwnedEditEvents::new(context, owned, deferred),
    }
}

fn normalize_focused_widget_edit_events(
    input: &mut egui::InputState,
    shortcuts: &ShortcutBindings,
) -> bool {
    normalize_widget_edit_events(input, shortcuts, None)
}

fn normalize_widget_edit_events(
    input: &mut egui::InputState,
    shortcuts: &ShortcutBindings,
    mut ownership: Option<(&mut Vec<egui::Event>, &mut Vec<egui::Event>)>,
) -> bool {
    let mut paste = false;
    input.events.retain_mut(|event| {
        let egui::Event::Key {
            key,
            physical_key,
            pressed: true,
            modifiers,
            ..
        } = event
        else {
            if matches!(
                event,
                egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)
            ) && let Some((owned, _)) = &mut ownership
            {
                owned.push(event.clone());
            }
            return true;
        };
        let original_key = physical_key.unwrap_or(*key);
        let command = match shortcuts.action_for_key_event(*key, *modifiers) {
            Some(ShortcutAction::Cut) => AppCommand::Cut,
            Some(ShortcutAction::Copy) => AppCommand::Copy,
            Some(ShortcutAction::Paste) => AppCommand::Paste,
            Some(ShortcutAction::Undo) => AppCommand::Undo,
            Some(ShortcutAction::Redo) => AppCommand::Redo,
            Some(ShortcutAction::SelectAll) => AppCommand::SelectAll,
            Some(_) => {
                if let Some((_, deferred)) = &mut ownership {
                    deferred.push(event.clone());
                }
                return false;
            }
            None => {
                return !(modifiers.command
                    && matches!(key, egui::Key::A | egui::Key::Y | egui::Key::Z));
            }
        };
        match command {
            AppCommand::Cut => *event = egui::Event::Cut,
            AppCommand::Copy => *event = egui::Event::Copy,
            AppCommand::Paste => {
                paste = true;
                return false;
            }
            _ => {
                let shortcut = standard_text_edit_shortcut(command).unwrap();
                *event = egui::Event::Key {
                    key: shortcut.logical_key,
                    physical_key: Some(original_key),
                    pressed: true,
                    repeat: false,
                    modifiers: shortcut.modifiers,
                };
            }
        }
        if let Some((owned, _)) = &mut ownership {
            owned.push(event.clone());
        }
        true
    });
    paste
}

fn standard_text_edit_shortcut(command: AppCommand) -> Option<KeyboardShortcut> {
    let (modifiers, key) = match command {
        AppCommand::Undo => (Modifiers::COMMAND, egui::Key::Z),
        AppCommand::Redo => (Modifiers::COMMAND | Modifiers::SHIFT, egui::Key::Z),
        AppCommand::SelectAll => (Modifiers::COMMAND, egui::Key::A),
        _ => return None,
    };
    Some(KeyboardShortcut::new(modifiers, key))
}

fn source_mutating_command(command: AppCommand) -> bool {
    matches!(
        command,
        AppCommand::Undo
            | AppCommand::Redo
            | AppCommand::RedoAlternate
            | AppCommand::Cut
            | AppCommand::Paste
            | AppCommand::ToggleComment
            | AppCommand::Format
            | AppCommand::FormatTexCodeBlock
            | AppCommand::Autofix
            | AppCommand::CommentUnusedTexLabels
            | AppCommand::UnnumberUnusedTexEquations
            | AppCommand::AddMissingTexLabels
            | AppCommand::NewTable
            | AppCommand::EditTable
    )
}

fn clamp_cursor_range(mut range: CCursorRange, len: usize) -> CCursorRange {
    range.primary.index.0 = range.primary.index.0.min(len);
    range.secondary.index.0 = range.secondary.index.0.min(len);
    range
}

#[derive(Debug, Clone)]
struct CommentEdit {
    at: usize,
    remove: usize,
    insert: String,
}

struct CommentChange {
    source: String,
    selection: Range<usize>,
    lines: usize,
    uncommented: bool,
}

fn toggle_line_comments(
    source: &str,
    selected: Range<usize>,
    cursor: usize,
    prefix: &str,
) -> Option<CommentChange> {
    let chars = source.chars().collect::<Vec<_>>();
    let len = chars.len();
    let start = selected.start.min(len);
    let end = selected.end.min(len).max(start);
    let line_start = chars[..start]
        .iter()
        .rposition(|character| *character == '\n')
        .map_or(0, |index| index + 1);
    // A zero-column endpoint belongs to its line when it is the active caret.
    // A reversed selection's anchor must not pull an extra line into the edit.
    let last_selected = if cursor.min(len) == end {
        end
    } else {
        end.saturating_sub(1).max(start)
    };
    let line_end = chars[last_selected..]
        .iter()
        .position(|character| *character == '\n')
        .map_or(len, |offset| last_selected + offset);

    let mut line_starts = vec![line_start];
    for (index, character) in chars.iter().enumerate().take(line_end).skip(line_start) {
        if *character == '\n' {
            line_starts.push(index + 1);
        }
    }
    let cursor_line = chars[..cursor.min(len)]
        .iter()
        .rposition(|character| *character == '\n')
        .map_or(0, |index| index + 1);
    let mut edits = Vec::new();
    let mut commentable_lines = Vec::new();
    for line in line_starts {
        let mut content = line;
        while content < len && matches!(chars[content], ' ' | '\t') {
            content += 1;
        }
        let is_blank = content >= len || matches!(chars[content], '\r' | '\n');
        if !is_blank || line == cursor_line {
            commentable_lines.push(content);
        }
    }
    if commentable_lines.is_empty() {
        return None;
    }
    let marker: Vec<_> = prefix.trim_end().chars().collect();
    if marker.is_empty() {
        return None;
    }
    let uncomment = commentable_lines
        .iter()
        .all(|&content| chars.get(content..content + marker.len()) == Some(marker.as_slice()));
    for content in commentable_lines {
        if uncomment {
            let remove =
                marker.len() + usize::from(chars.get(content + marker.len()) == Some(&' '));
            edits.push(CommentEdit {
                at: content,
                remove,
                insert: String::new(),
            });
        } else {
            edits.push(CommentEdit {
                at: content,
                remove: 0,
                insert: prefix.to_owned(),
            });
        }
    }
    let mut output = chars;
    for edit in edits.iter().rev() {
        let replacement = edit.insert.chars().collect::<Vec<_>>();
        output.splice(edit.at..edit.at + edit.remove, replacement);
    }
    let map = |index: usize| {
        let mut delta = 0isize;
        for edit in &edits {
            let insert_len = edit.insert.chars().count() as isize;
            let remove_len = edit.remove as isize;
            if index < edit.at {
                break;
            }
            if index <= edit.at + edit.remove {
                return (edit.at as isize + delta + insert_len).max(0) as usize;
            }
            delta += insert_len - remove_len;
        }
        (index as isize + delta).max(0) as usize
    };
    Some(CommentChange {
        source: output.into_iter().collect(),
        selection: map(start)..map(end),
        lines: edits.len(),
        uncommented: uncomment,
    })
}

fn menu_row(ui: &mut egui::Ui, label: &str, right: &str) -> egui::Response {
    let size = egui::vec2(ui.available_width().max(1.0), METRICS.menu.row_height);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe(&format!("menu.{label}"), &response);
    // Framed buttons paint a permanent box behind every row. Menu rows stay
    // clean and only the hovered row carries a fill. Note the fill must not
    // reuse `hovered.weak_bg_fill`: the theme sets it to the same elevated
    // surface as the menu card itself, which made hover invisible.
    if response.hovered() {
        let visuals = ui.visuals();
        ui.painter().rect_filled(
            rect,
            visuals.widgets.hovered.corner_radius,
            visuals.faint_bg_color,
        );
        ui.painter().rect_stroke(
            rect,
            visuals.widgets.hovered.corner_radius,
            visuals.widgets.hovered.bg_stroke,
            egui::StrokeKind::Inside,
        );
    }
    let enabled = ui.is_enabled();
    // Keep the accessible name identical to the framed button this replaced:
    // caption, shortcut text included.
    let accessible = if right.is_empty() {
        format!("{label} ")
    } else {
        format!("{label} {right}")
    };
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, accessible.clone())
    });
    let font = egui::TextStyle::Button.resolve(ui.style());
    let text_color = if ui.is_enabled() {
        ui.visuals().text_color()
    } else {
        ui.visuals().weak_text_color()
    };
    let pad = ui.spacing().button_padding.x;
    let caption = ui.fonts_mut(|fonts| {
        fonts.layout_job(popup_layout::menu_caption_job(
            ui.style(),
            label,
            text_color,
        ))
    });
    ui.painter().galley(
        rect.left_center() + egui::vec2(pad, -caption.size().y / 2.0),
        caption,
        text_color,
    );
    if !right.is_empty() {
        ui.painter().text(
            rect.right_center() - egui::vec2(pad, 0.0),
            egui::Align2::RIGHT_CENTER,
            right,
            font,
            ui.visuals().weak_text_color(),
        );
    }
    response
}

fn menu_item(ui: &mut egui::Ui, label: &str, shortcut: Option<KeyboardShortcut>) -> egui::Response {
    let right = shortcut.map(|shortcut| ui.ctx().format_shortcut(&shortcut));
    menu_row(ui, label, right.as_deref().unwrap_or(""))
}

fn menu_item_enabled(
    ui: &mut egui::Ui,
    enabled: bool,
    label: &str,
    shortcut: Option<KeyboardShortcut>,
) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| {
        let right = shortcut.map(|shortcut| ui.ctx().format_shortcut(&shortcut));
        menu_row(ui, label, right.as_deref().unwrap_or(""))
    })
    .inner
}

fn shortcut_tooltip(label: &str, shortcuts: &ShortcutBindings, action: ShortcutAction) -> String {
    shortcuts.display(action).map_or_else(
        || label.to_owned(),
        |shortcut| format!("{label} · {shortcut}"),
    )
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct CommandAvailability {
    empty_workspace: bool,
    can_undo: bool,
    can_redo: bool,
    can_redo_alternate: bool,
    saved_document: bool,
    typesetting_document: bool,
    autofix_document: bool,
    tex_quick_fix: bool,
    tex_file_refactor: bool,
    source_preview: bool,
    printable_pdf: bool,
    interactive_preview: bool,
    new_table: bool,
    edit_table: bool,
    source_read_only: bool,
}

impl CommandAvailability {
    fn allows(self, requirement: CommandRequirement) -> bool {
        match requirement {
            CommandRequirement::Always => true,
            CommandRequirement::NewTable => self.new_table,
            CommandRequirement::EditTable => self.edit_table,
            CommandRequirement::SavedDocument => self.saved_document,
            CommandRequirement::LocalVersions => {
                crate::file_versions::AVAILABLE && self.saved_document && !self.source_read_only
            }
            CommandRequirement::Undo => self.can_undo,
            CommandRequirement::Redo => self.can_redo,
            CommandRequirement::RedoAlternate => self.can_redo_alternate,
            CommandRequirement::UndoVersions => {
                !self.source_read_only && (self.can_undo || self.can_redo)
            }
            CommandRequirement::TypesettingDocument => self.typesetting_document,
            CommandRequirement::AutofixDocument => self.autofix_document,
            CommandRequirement::TexQuickFix => self.tex_quick_fix,
            CommandRequirement::TexFileRefactor => self.tex_file_refactor,
            CommandRequirement::SourcePreview => self.source_preview,
            CommandRequirement::PrintablePdf => self.printable_pdf,
            CommandRequirement::InteractivePreview => self.interactive_preview,
        }
    }
}

fn show_command_popup_ui(
    ui: &mut egui::Ui,
    menu: CommandMenu,
    availability: CommandAvailability,
    shortcuts: &ShortcutBindings,
    action: &mut Option<AppPopupAction>,
) {
    ui.spacing_mut().item_spacing.y = theme::SPACE.small;
    let mut previous_section = None;
    for spec in command_specs(menu) {
        if previous_section.is_some_and(|section| section != spec.section) {
            ui.add(egui::Separator::default().spacing(theme::SPACE.control));
        }
        let enabled = if availability.empty_workspace {
            workspace_view::empty_workspace_command(spec.command)
        } else {
            availability.allows(spec.requirement)
                && !(availability.source_read_only && source_mutating_command(spec.command))
        };
        let shortcut = shortcuts.egui(spec.shortcut_action);
        if menu_item_enabled(ui, enabled, spec.title, shortcut).clicked() {
            *action = Some(AppPopupAction::Command(spec.command));
        }
        previous_section = Some(spec.section);
    }
}

fn show_file_popup_ui(
    ui: &mut egui::Ui,
    source_preview: bool,
    printable_pdf: bool,
    rename_path: Option<&Path>,
    tex_file_refactor: bool,
    shortcuts: &ShortcutBindings,
    action: &mut Option<AppPopupAction>,
) {
    show_command_popup_ui(
        ui,
        CommandMenu::File,
        CommandAvailability {
            saved_document: rename_path.is_some(),
            source_preview,
            printable_pdf,
            tex_file_refactor,
            ..Default::default()
        },
        shortcuts,
        action,
    );
}

fn show_edit_popup_ui(
    ui: &mut egui::Ui,
    availability: CommandAvailability,
    shortcuts: &ShortcutBindings,
    action: &mut Option<AppPopupAction>,
) {
    show_command_popup_ui(ui, CommandMenu::Edit, availability, shortcuts, action);
}

fn show_view_popup_ui(
    ui: &mut egui::Ui,
    availability: CommandAvailability,
    shortcuts: &ShortcutBindings,
    action: &mut Option<AppPopupAction>,
) {
    show_command_popup_ui(ui, CommandMenu::View, availability, shortcuts, action);
}

fn show_workspace_popup_ui(
    ui: &mut egui::Ui,
    path: &Path,
    is_file: bool,
    preview_selected: bool,
    mutable: bool,
    action: &mut Option<AppPopupAction>,
) {
    workspace_open_menu(ui, path, is_file, preview_selected, action);
    let new_file = menu_item_enabled(
        ui,
        mutable,
        if is_file {
            "New file next to this file…"
        } else {
            "New file in this folder…"
        },
        None,
    );
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe("menu.workspace.new_file", &new_file);
    if new_file.clicked() {
        let directory = if is_file {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        *action = Some(AppPopupAction::Workspace(WorkspaceMenuAction::NewFile {
            directory: directory.to_path_buf(),
            tex: is_file && crate::document::is_tex_path(path),
        }));
    }
    let duplicate = menu_item_enabled(ui, mutable, "Duplicate…", None);
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe("menu.workspace.duplicate", &duplicate);
    if duplicate.clicked() {
        *action = Some(AppPopupAction::Workspace(WorkspaceMenuAction::Duplicate(
            path.to_path_buf(),
        )));
    }
    if menu_item_enabled(ui, mutable && is_file, "Delete…", None).clicked() {
        *action = Some(AppPopupAction::Workspace(WorkspaceMenuAction::Delete(
            path.to_path_buf(),
        )));
    }
    if menu_item_enabled(ui, mutable && is_file, "Rename…", None).clicked() {
        *action = Some(AppPopupAction::Workspace(WorkspaceMenuAction::Rename(
            path.to_path_buf(),
        )));
    }
    workspace_location_menu(ui, path, is_file, action);
}

fn workspace_open_menu(
    ui: &mut egui::Ui,
    path: &Path,
    is_file: bool,
    preview_selected: bool,
    action: &mut Option<AppPopupAction>,
) {
    ui.spacing_mut().item_spacing.y = theme::SPACE.small;
    if menu_item_enabled(ui, is_file, "Open", None).clicked() {
        *action = Some(AppPopupAction::Workspace(WorkspaceMenuAction::Open(
            path.to_path_buf(),
        )));
    }
    if menu_item_enabled(ui, is_file, "Open in New Window", None).clicked() {
        *action = Some(AppPopupAction::Workspace(
            WorkspaceMenuAction::OpenInNewWindow(path.to_path_buf()),
        ));
    }
    let can_preview = is_file && LanguageSupport::path_can_build(path);
    let preview_label = if preview_selected {
        "Preview source"
    } else {
        "Use for preview"
    };
    let preview = menu_item_enabled(ui, can_preview && !preview_selected, preview_label, None);
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe("menu.workspace.preview", &preview);
    if preview.clicked() {
        *action = Some(AppPopupAction::Workspace(
            WorkspaceMenuAction::TogglePreview(path.to_path_buf()),
        ));
    }
}

fn workspace_location_menu(
    ui: &mut egui::Ui,
    path: &Path,
    is_file: bool,
    action: &mut Option<AppPopupAction>,
) {
    ui.add(egui::Separator::default().spacing(theme::SPACE.control));
    if is_file {
        for kind in [
            WorkspaceCopyKind::FileName,
            WorkspaceCopyKind::FilePath,
            WorkspaceCopyKind::RelativePath,
        ] {
            if menu_item(ui, workspace_copy_kind_label(kind), None).clicked() {
                *action = Some(AppPopupAction::Workspace(WorkspaceMenuAction::Copy {
                    path: path.to_path_buf(),
                    kind,
                }));
            }
        }
    } else if menu_item(ui, "Copy Path", None).clicked() {
        *action = Some(AppPopupAction::Workspace(WorkspaceMenuAction::Copy {
            path: path.to_path_buf(),
            kind: WorkspaceCopyKind::FilePath,
        }));
    }
    if menu_item(ui, reveal_label(), None).clicked() {
        *action = Some(AppPopupAction::Workspace(WorkspaceMenuAction::Reveal(
            path.to_path_buf(),
        )));
    }
}

fn workspace_snapshot_font_files(snapshot: &WorkspaceSnapshot) -> Vec<PathBuf> {
    fn collect(nodes: &[WorkspaceNode], files: &mut Vec<PathBuf>) {
        for node in nodes {
            if node.is_directory() && ignored_workspace_directory(&node.path) {
                continue;
            }
            if node.is_file() && is_font_path(&node.path) {
                files.push(node.path.clone());
            }
            collect(&node.children, files);
        }
    }

    let mut files = Vec::new();
    collect(&snapshot.nodes, &mut files);
    files.sort();
    files
}

const fn workspace_copy_kind_label(kind: WorkspaceCopyKind) -> &'static str {
    match kind {
        WorkspaceCopyKind::FileName => "Copy File Name",
        WorkspaceCopyKind::FilePath => "Copy File Path",
        WorkspaceCopyKind::RelativePath => "Copy Relative Path",
    }
}

const fn workspace_copy_kind_description(kind: WorkspaceCopyKind) -> &'static str {
    match kind {
        WorkspaceCopyKind::FileName => "file name",
        WorkspaceCopyKind::FilePath => "file path",
        WorkspaceCopyKind::RelativePath => "relative path",
    }
}

fn workspace_copy_text(path: &Path, root: &Path, kind: WorkspaceCopyKind) -> Option<String> {
    match kind {
        WorkspaceCopyKind::FileName => path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned()),
        WorkspaceCopyKind::FilePath => Some(path.display().to_string()),
        WorkspaceCopyKind::RelativePath => path
            .strip_prefix(root)
            .ok()
            .map(|relative| relative.display().to_string()),
    }
}

fn editor_web_link_at(data: &mut EditorDerivedData, char_index: usize) -> Option<String> {
    data.web_link_at(char_index)
        .and_then(|target| normalize_browser_link_target(&target))
}

fn editor_web_link_click_target(
    data: &mut EditorDerivedData,
    char_index: usize,
    clicked: bool,
    command: bool,
) -> Option<String> {
    (clicked && command)
        .then(|| editor_web_link_at(data, char_index))
        .flatten()
}

#[cfg(test)]
fn prepared_editor_data(source: &str) -> EditorDerivedData {
    let mut data = EditorDerivedData::default();
    data.prepare_source(&crate::document::DocumentSnapshot::fixture(
        DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(1), 0, 0),
        source,
    ));
    data
}

#[cfg(test)]
fn typst_font_argument_at(source: &str, char_index: usize) -> Option<FontArgumentTarget> {
    prepared_editor_data(source).font_argument_at(char_index)
}

#[cfg(test)]
fn typst_web_link_at(source: &str, char_index: usize) -> Option<String> {
    editor_web_link_at(&mut prepared_editor_data(source), char_index)
}

#[cfg(test)]
fn typst_web_link_click_target(
    source: &str,
    char_index: usize,
    clicked: bool,
    command: bool,
) -> Option<String> {
    editor_web_link_click_target(
        &mut prepared_editor_data(source),
        char_index,
        clicked,
        command,
    )
}

fn normalize_browser_link_target(target: &str) -> Option<String> {
    let target = target.trim();
    if target.is_empty() {
        return None;
    }
    let target = if target
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("www."))
    {
        format!("https://{target}")
    } else {
        target.to_owned()
    };
    let url = url::Url::parse(&target).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.to_string())
}

fn show_document_font_selector_ui(
    ui: &mut egui::Ui,
    catalog: &FontCatalog,
    target: &FontArgumentTarget,
    action: &mut Option<AppPopupAction>,
) {
    ui.label(RichText::new("Document font").strong());
    ui.label(
        RichText::new("Replace this text(font: …) value")
            .size(theme::TYPE.supporting)
            .weak(),
    );
    ui.separator();
    let families = catalog.document_family_names();
    if families.is_empty() {
        ui.label(RichText::new("Scanning installed and workspace fonts…").weak());
        return;
    }
    let query_id = ui.id().with("document-font-search");
    let mut query = ui
        .ctx()
        .data(|data| data.get_temp::<String>(query_id).unwrap_or_default());
    ui.add(egui::TextEdit::singleline(&mut query).hint_text("Search fonts"));
    ui.ctx()
        .data_mut(|data| data.insert_temp(query_id, query.clone()));
    for family in families
        .into_iter()
        .filter(|family| crate::completion::fuzzy_score(family, &query).is_some())
    {
        let response = menu_item(ui, family, None);
        let response = response.on_hover_ui(|ui| {
            if let Some(font) = catalog.families().iter().find(|font| font.name == family) {
                crate::font_preview::show(ui, "document-font", font);
            }
        });
        if response.clicked() {
            *action = Some(AppPopupAction::SetDocumentFont {
                target: target.clone(),
                family: family.to_owned(),
            });
            ui.close();
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct EditorContextMenuOptions<'a> {
    can_undo: bool,
    can_redo: bool,
    has_selection: bool,
    can_format: bool,
    can_sync_preview: bool,
    link: Option<&'a str>,
    table: Option<&'a BoundTableTarget>,
    math: Option<&'a crate::math_conversion::Target>,
    liquid_selection: Option<&'a liquid::BoundSelection>,
    diagnostic_fix: Option<&'a diagnostic_fix::BoundDiagnostic>,
    refactor: Option<&'a tex_refactor::MenuTarget>,
}

/// Hover-opened side menu for math conversion choices. The popup reserves a
/// flyout column beside the parent menu; hovering the parent row reveals the
/// choices there, and leaving both closes it. A math target with a single
/// alternative (Typst) renders as one direct row instead. Returns the clicked
/// choice.
fn math_convert_submenu(
    ui: &mut egui::Ui,
    math: &crate::math_conversion::Target,
    content: &Rect,
    geometry: &popup_layout::EditorMenuGeometry,
) -> Option<&'static str> {
    if let Some((label, choice)) = math.single_alternative() {
        return menu_row(ui, label, "").clicked().then_some(choice);
    }
    let id = ui.id().with("math-convert-submenu");
    let mut open: bool = ui.data(|data| data.get_temp(id).unwrap_or(false));
    let snapshot_open = qa::math_conversion_flyout_open(ui.ctx());
    open |= snapshot_open;
    let row = menu_row(ui, "Convert to…", "›");
    if row.hovered() || row.clicked() {
        open = true;
    }
    let mut choice = None;
    if open {
        let frame = theme::menu_card_frame(ui.style());
        let margins = frame.total_margin().sum();
        let flyout_height = editor_menu_content_height(math.choices().len(), 0) + margins.y;
        let top = row.rect.top().clamp(
            content.top(),
            (content.bottom() - flyout_height).max(content.top()),
        );
        // Attach the flyout card to the parent card's right border, overlapping
        // it by one border width so the two read as one continuous surface.
        let column = editor_parent_column(*content, geometry);
        let flyout_pos = Pos2::new(
            column.min.x + column.width()
                - METRICS.popup.menu_outer_margin as f32
                - frame.stroke.width,
            top,
        );
        let flyout = egui::Area::new(id.with("flyout"))
            .order(egui::Order::Foreground)
            .fixed_pos(flyout_pos)
            .show(ui.ctx(), |ui| {
                frame.show(ui, |ui| {
                    // Bound the column: auto-sized areas offer viewport-wide
                    // space, which would balloon the buttons and shove the
                    // card off its reserved column when constrained.
                    ui.set_width(geometry.submenu_content);
                    for name in math.choices() {
                        if menu_item(ui, name, None).clicked() {
                            choice = Some(*name);
                        }
                    }
                });
            });
        // A few pixels of grace across the seam keep fast pointer moves inside.
        let inside = flyout.response.hovered()
            || ui
                .ctx()
                .pointer_hover_pos()
                .is_some_and(|pointer| flyout.response.rect.expand(3.0).contains(pointer));
        if !row.hovered() && !inside && !snapshot_open {
            open = false;
        }
    }
    ui.data_mut(|data| data.insert_temp(id, open));
    choice
}

fn show_editor_context_menu_ui(
    ui: &mut egui::Ui,
    options: EditorContextMenuOptions<'_>,
    shortcuts: &ShortcutBindings,
    action: &mut Option<EditorMenuAction>,
) {
    ui.spacing_mut().item_spacing.y = theme::SPACE.small;
    let content = ui.max_rect();
    // Measure from the same row list as window sizing so the popup stretches
    // to fit its actual content; without a TeX flyout the menu is a single
    // plain card (a Typst target contributes one direct row, not a flyout).
    let specs = editor_menu_row_specs(
        options.link.is_some(),
        options.table.is_some(),
        options.math,
        options.can_format,
        options
            .refactor
            .map_or(&[], |target| target.actions.as_slice()),
        shortcuts,
        &|chord| ui.ctx().format_shortcut(&chord),
    );
    let separators = editor_menu_separators(
        options.link.is_some(),
        options.table.is_some(),
        options.can_format,
    );
    let has_flyout = options
        .math
        .is_some_and(|math| math.single_alternative().is_none());
    let choices = options
        .math
        .filter(|_| has_flyout)
        .map(|math| math.choices())
        .unwrap_or(&[]);
    let geometry = editor_menu_geometry(ui.ctx(), ui.style(), &specs, choices, separators);
    if !has_flyout {
        editor_menu_rows(ui, options, shortcuts, action, &content, &geometry);
        return;
    }
    // The parent card spans only its own column so the flyout reserve stays
    // transparent until the flyout card opens beside it.
    let column = editor_parent_column(content, &geometry);
    let mut column_ui = ui.new_child(egui::UiBuilder::new().max_rect(column));
    theme::menu_card_frame(column_ui.style())
        .outer_margin(egui::Margin::ZERO)
        .show(&mut column_ui, |ui| {
            editor_menu_rows(ui, options, shortcuts, action, &content, &geometry);
        });
}

fn editor_menu_rows(
    ui: &mut egui::Ui,
    options: EditorContextMenuOptions<'_>,
    shortcuts: &ShortcutBindings,
    action: &mut Option<EditorMenuAction>,
    content: &Rect,
    geometry: &popup_layout::EditorMenuGeometry,
) {
    if let Some(link) = options.link {
        if menu_item(ui, "Open Link in Browser", None).clicked() {
            *action = Some(EditorMenuAction::OpenLink(link.to_owned()));
            ui.close();
        }
        ui.add(egui::Separator::default().spacing(theme::SPACE.control));
    }
    if let Some(math) = options.math
        && let Some(choice) = math_convert_submenu(ui, math, content, geometry)
    {
        *action = Some(EditorMenuAction::ConvertMath(
            math.clone(),
            (*choice).into(),
        ));
        ui.close();
    }
    if let Some(menu) = options.refactor {
        for &operation in &menu.actions {
            let response = menu_item(ui, operation.label(), None);
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::observe(operation.target(), &response);
            if response.clicked() {
                *action = Some(EditorMenuAction::Refactor(menu.target.clone(), operation));
                ui.close();
            }
        }
    }
    if let Some(table) = options.table {
        if menu_item(ui, "Edit Table…", None).clicked() {
            *action = Some(EditorMenuAction::EditTable(table.clone()));
            ui.close();
        }
        ui.add(egui::Separator::default().spacing(theme::SPACE.control));
    }
    if menu_item_enabled(
        ui,
        options.can_undo,
        "Undo",
        shortcuts.egui(ShortcutAction::Undo),
    )
    .clicked()
    {
        *action = Some(EditorMenuAction::Command(AppCommand::Undo));
        ui.close();
    }
    if menu_item_enabled(
        ui,
        options.can_redo,
        "Redo",
        shortcuts.egui(ShortcutAction::Redo),
    )
    .clicked()
    {
        *action = Some(EditorMenuAction::Command(AppCommand::Redo));
        ui.close();
    }
    ui.add(egui::Separator::default().spacing(theme::SPACE.control));
    if menu_item_enabled(
        ui,
        options.has_selection,
        "Cut",
        shortcuts.egui(ShortcutAction::Cut),
    )
    .clicked()
    {
        *action = Some(EditorMenuAction::Command(AppCommand::Cut));
        ui.close();
    }
    if menu_item_enabled(
        ui,
        options.has_selection,
        "Copy",
        shortcuts.egui(ShortcutAction::Copy),
    )
    .clicked()
    {
        *action = Some(EditorMenuAction::Command(AppCommand::Copy));
        ui.close();
    }
    if menu_item(ui, "Paste", shortcuts.egui(ShortcutAction::Paste)).clicked() {
        *action = Some(EditorMenuAction::Command(AppCommand::Paste));
        ui.close();
    }
    if menu_item(ui, "Select All", shortcuts.egui(ShortcutAction::SelectAll)).clicked() {
        *action = Some(EditorMenuAction::Command(AppCommand::SelectAll));
        ui.close();
    }
    if menu_item_enabled(
        ui,
        options.liquid_selection.is_some(),
        liquid::MENU_LABEL,
        None,
    )
    .clicked()
    {
        *action = options
            .liquid_selection
            .cloned()
            .map(EditorMenuAction::Liquid);
        ui.close();
    }
    if menu_item_enabled(
        ui,
        options.diagnostic_fix.is_some(),
        diagnostic_fix::MENU_LABEL,
        None,
    )
    .clicked()
    {
        *action = options
            .diagnostic_fix
            .cloned()
            .map(Box::new)
            .map(EditorMenuAction::SuggestFix);
        ui.close();
    }
    if menu_item(
        ui,
        "Toggle Comment",
        shortcuts.egui(ShortcutAction::ToggleComment),
    )
    .clicked()
    {
        *action = Some(EditorMenuAction::Command(AppCommand::ToggleComment));
        ui.close();
    }
    if menu_item_enabled(
        ui,
        options.can_sync_preview,
        "Reveal in Preview",
        shortcuts.egui(ShortcutAction::SyncPreview),
    )
    .clicked()
    {
        *action = Some(EditorMenuAction::Command(AppCommand::SyncPreview));
        ui.close();
    }
    if options.can_format {
        ui.add(egui::Separator::default().spacing(theme::SPACE.control));
        if menu_item(
            ui,
            "Format Document",
            shortcuts.egui(ShortcutAction::Format),
        )
        .clicked()
        {
            *action = Some(EditorMenuAction::Command(AppCommand::Format));
            ui.close();
        }
    }
}

fn prepare_table_source_edit(
    source: &str,
    document_key: DocumentKey,
    dialog: &TypstTableEditorDialog,
) -> Result<PreparedTableSourceEdit, String> {
    if document_key != dialog.document_key {
        return Err("The document changed while the table editor was open. Reopen the table to edit the latest source.".to_owned());
    }
    let SourceEdit {
        range,
        mut replacement,
    } = dialog
        .table
        .source_edit()
        .map_err(|error| format!("Cannot apply this table: {error}"))?;
    if let Some(prefix) = dialog.insertion_prefix {
        replacement.insert_str(0, prefix);
    }
    let byte_range = char_range_to_byte_range(source, range.clone())
        .ok_or_else(|| "The table range is no longer valid".to_owned())?;
    if source.get(byte_range.clone()) != Some(dialog.original_call.as_str()) {
        return Err(
            "The table source changed while the table editor was open. Reopen it to continue."
                .to_owned(),
        );
    }
    let cursor = range.start + replacement.chars().count();
    Ok(PreparedTableSourceEdit {
        byte_range,
        replacement,
        cursor,
    })
}

fn char_range_to_byte_range(source: &str, range: Range<usize>) -> Option<Range<usize>> {
    let start = char_index_to_byte(source, range.start)?;
    let end = char_index_to_byte(source, range.end)?;
    Some(start..end)
}

fn char_index_to_byte(source: &str, index: usize) -> Option<usize> {
    if index == source.chars().count() {
        Some(source.len())
    } else {
        source.char_indices().nth(index).map(|(byte, _)| byte)
    }
}

fn char_range_slice(source: &str, range: Range<usize>) -> Option<&str> {
    source.get(char_range_to_byte_range(source, range)?)
}

fn push_status_log_entry(entries: &mut VecDeque<StatusLogEntry>, entry: StatusLogEntry) {
    entries.push_front(entry);
    entries.truncate(STATUS_LOG_LIMIT);
}

fn count_label(count: usize, singular: &str, plural: &str) -> String {
    let noun = if count == 1 { singular } else { plural };
    format!("{count} {noun}")
}

fn settings_heading(ui: &mut egui::Ui, section: SettingsSection) {
    ui.heading(section.title());
}

fn settings_highlight_id(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::new(("settings-search-highlight", viewport))
}

fn settings_highlight(
    context: &egui::Context,
    viewport: egui::ViewportId,
) -> Option<SettingsTarget> {
    context
        .data(|data| {
            data.get_temp::<(SettingsTarget, std::time::Instant)>(settings_highlight_id(viewport))
        })
        .filter(|(_, until)| std::time::Instant::now() < *until)
        .map(|(target, _)| target)
}

fn settings_target_anchor(
    ui: &mut egui::Ui,
    target: SettingsTarget,
    pending: &mut Option<SettingsTarget>,
) {
    let rect = Rect::from_min_size(
        ui.next_widget_position(),
        Vec2::new(
            ui.available_width().max(1.0),
            ui.spacing().interact_size.y.max(METRICS.icon.button_size.y),
        ),
    );
    if take_settings_scroll_target(pending, target) {
        ui.scroll_to_rect(rect, Some(Align::Min));
        settings_navigation::focus_target(ui, target, rect);
    }
    if settings_highlight(ui.ctx(), ui.ctx().viewport_id()) == Some(target) {
        let accent = theme::palette(ui.ctx()).accent;
        ui.painter()
            .rect_filled(rect, 3.0, accent.gamma_multiply(0.22));
        ui.painter().rect_stroke(
            rect,
            3.0,
            egui::Stroke::new(1.0, accent),
            egui::StrokeKind::Inside,
        );
    }
}

fn consume_preview_zoom_shortcut(
    input: &mut egui::InputState,
    shortcuts: &ShortcutBindings,
) -> Option<PreviewZoomAction> {
    for (shortcut_action, action) in [
        (ShortcutAction::PreviewZoomIn, PreviewZoomAction::In),
        (ShortcutAction::PreviewZoomOut, PreviewZoomAction::Out),
        (ShortcutAction::PreviewZoomReset, PreviewZoomAction::Reset),
    ] {
        if shortcuts
            .egui(shortcut_action)
            .is_some_and(|shortcut| input.consume_shortcut(&shortcut))
        {
            return Some(action);
        }
    }
    None
}

fn consume_ui_scale_shortcut(
    input: &mut egui::InputState,
    shortcuts: &ShortcutBindings,
) -> Option<i16> {
    if shortcuts
        .egui(ShortcutAction::UiScaleIn)
        .is_some_and(|shortcut| input.consume_shortcut(&shortcut))
    {
        return Some(5);
    }
    shortcuts
        .egui(ShortcutAction::UiScaleOut)
        .is_some_and(|shortcut| input.consume_shortcut(&shortcut))
        .then_some(-5)
}

fn canonical_or_absolute(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_owned()
        } else {
            std::env::current_dir()
                .map(|directory| directory.join(path))
                .unwrap_or_else(|_| path.to_owned())
        }
    })
}

fn save_as_format_handoff(
    saved: bool,
    destination_kind: DocumentKind,
    key: DocumentKey,
) -> Option<DocumentKey> {
    (saved && destination_kind.is_typst_or_tex()).then_some(key)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InitialWorkspace {
    root: PathBuf,
    document: Option<PathBuf>,
}

/// Resolve a normal launch without presenting UI. Explicit file and folder
/// targets win; otherwise the newest still-existing workspace is restored,
/// with the process working directory as a first-run fallback.
fn resolve_initial_workspace(
    settings: &AppSettings,
    initial_path: Option<&Path>,
    working_directory: &Path,
) -> InitialWorkspace {
    let explicit_file = initial_path.filter(|path| path.is_file());
    let explicit_directory = initial_path.filter(|path| path.is_dir());
    let remembered_root = initial_path
        .is_none()
        .then(|| settings.existing_recent_workspaces().into_iter().next())
        .flatten();

    let root = if let Some(directory) = explicit_directory {
        canonical_or_absolute(directory)
    } else if let Some(parent) = explicit_file.and_then(Path::parent) {
        canonical_or_absolute(&discover_project_root(parent))
    } else if let Some(remembered_root) = remembered_root {
        canonical_or_absolute(&remembered_root)
    } else {
        canonical_or_absolute(&discover_project_root(working_directory))
    };

    let document = explicit_file.map(canonical_or_absolute).or_else(|| {
        initial_path
            .is_none()
            .then(|| remembered_document(settings, &root))
            .flatten()
    });

    InitialWorkspace { root, document }
}

fn remembered_document(settings: &AppSettings, requested_root: &Path) -> Option<PathBuf> {
    let root = canonical_or_absolute(requested_root);
    let key = root.to_str()?;
    let stored = settings.last_opened_files.get(key)?;
    if stored.is_empty() {
        return None;
    }
    let path = Path::new(stored).canonicalize().ok()?;
    (path.is_file() && path.starts_with(&root) && crate::document::supports_path(&path))
        .then_some(path)
}

fn trim_file_history(history: &mut BTreeMap<String, String>, keep: &str) {
    const MAX_PROJECT_HISTORY: usize = 64;
    while history.len() > MAX_PROJECT_HISTORY {
        let Some(stale) = history.keys().find(|key| key.as_str() != keep).cloned() else {
            break;
        };
        history.remove(&stale);
    }
}

fn reveal_label() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Reveal in Finder"
    }
    #[cfg(target_os = "windows")]
    {
        "Show in Explorer"
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        "Show in File Manager"
    }
}

fn reveal_in_file_manager(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .status();
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("explorer")
        .arg(format!("/select,{}", path.display()))
        .status();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let status = std::process::Command::new("xdg-open")
        .arg(path.parent().unwrap_or(path))
        .status();

    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("File manager exited with {status}")),
        Err(error) => Err(format!("Could not open the file manager: {error}")),
    }
}

fn atomic_write(
    path: &Path,
    contents: &[u8],
) -> Result<tiptoptyp::save_transaction::WriteDurability, String> {
    crate::private_workspace::AtomicFileWriter::write(path, contents)
        .map_err(|error| format!("Could not replace {}: {error}", path.display()))
}

fn discover_project_root(source_dir: &Path) -> PathBuf {
    source_dir
        .ancestors()
        .find(|ancestor| ancestor.join("typst.toml").is_file() || ancestor.join(".git").exists())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| source_dir.to_path_buf())
}

fn preserve_workspace_snapshot_for_open(
    snapshot_root: Option<&Path>,
    workspace_root: &Path,
    path: &Path,
) -> bool {
    snapshot_root.is_some_and(|snapshot_root| same_path(snapshot_root, workspace_root))
        && path.starts_with(workspace_root)
}

#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod cross_owner_test;
#[cfg(test)]
mod editor_coordinates_tests;
#[cfg(test)]
mod language_parity_tests;
#[cfg(test)]
mod tests;
