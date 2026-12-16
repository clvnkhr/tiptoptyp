//! Explorer sections and rows: borrowed presentation inputs and returned actions.
use super::icons::quiet_square_icon_button;
use super::{
    FileDropTarget, METRICS, TooltipPlacement, UiIcon, approximate_char_capacity,
    clipped_panel_content_ui, error_color, icon_button, native_hover_text, offer_asset_hover,
    offer_file_drop_target, offer_folder_row_drop, paint_ui_icon, static_icon, tail_elide,
};
use crate::workspace::{WorkspaceNode, WorkspaceSnapshot};
use crate::{
    document::{DocumentKey, DocumentSession},
    explorer::{
        ExplorerFocusRequest, ExplorerOrder, ExplorerPanelState, ExplorerSection, WorkspaceMatches,
    },
    project_index::ProjectIndex,
    theme,
};
use eframe::egui::Color32;
use eframe::egui::{self, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use egui_ltreeview::{Action as TreeAction, NodeBuilder, TreeView, TreeViewBuilder, TreeViewState};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

mod undo_history;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WorkspaceStatusTone {
    Ready,
    Busy,
    Warning,
    Error,
    Offline,
}

impl WorkspaceStatusTone {
    fn color(self, palette: theme::Palette) -> Color32 {
        match self {
            Self::Ready => palette.success,
            Self::Busy => palette.accent,
            Self::Warning => palette.warning,
            Self::Error => palette.error,
            Self::Offline => palette.neutral,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WorkspaceStatus<'a> {
    pub text: &'a str,
    pub tone: WorkspaceStatusTone,
}

const WORKSPACE_STATUS_WIDTH: f32 = 12.0;
const WORKSPACE_STATUS_RADIUS: f32 = 3.0;

#[derive(Clone, Copy)]
pub(super) struct History<'a> {
    pub document: &'a DocumentSession,
    pub comparison: Option<super::history_diff::Selection>,
}

pub(super) struct Input<'a> {
    pub root: &'a Path,
    pub label: &'a str,
    pub status: Option<WorkspaceStatus<'a>>,
    pub snapshot: Option<&'a Arc<WorkspaceSnapshot>>,
    pub index: &'a ProjectIndex,
    pub tex_labels: Option<&'a crate::tex::labels::CompiledLabels>,
    pub history: Option<History<'a>>,
    pub project_kind: crate::document::DocumentKind,
    pub active: Option<&'a Path>,
    pub preview: Option<&'a Path>,
    pub statuses: &'a crate::git::editor::FileStatuses,
    pub error: Option<&'a str>,
    pub order: ExplorerOrder,
    pub git_visible: bool,
    pub read_only: bool,
    pub tex: bool,
    pub handwriting: crate::settings::HandwritingSettings,
}

pub(super) struct ContextMenu {
    pub anchor: Pos2,
    pub path: PathBuf,
    pub is_file: bool,
}

/// Bounded output: painting cannot start scans, navigation or Git operations.
#[derive(Default)]
pub(super) struct Output {
    pub change_root: bool,
    pub refresh: bool,
    pub repaint: bool,
    pub insert_symbol: Option<crate::handwriting::Insertion>,
    pub packages: bool,
    pub tex_documentation: Option<String>,
    pub open: Option<PathBuf>,
    pub index_target: Option<(PathBuf, usize)>,
    pub history_target: Option<(DocumentKey, usize)>,
    pub history_diff: Option<super::history_diff::Selection>,
    pub comparison_bottom: Option<f32>,
    pub context_menu: Option<ContextMenu>,
    pub git: Option<crate::git::view::Output>,
}

/// The name owns the flexible column; an optional status gets only its fixed
/// dot lane. Normal workspaces reserve no lane or inter-column spacing.
fn workspace_header_label(
    ui: &mut egui::Ui,
    label: &str,
    status: Option<WorkspaceStatus<'_>>,
) -> egui::Response {
    let gap = ui.spacing().item_spacing.x;
    let status_width = status.map_or(0.0, |_| WORKSPACE_STATUS_WIDTH + gap);
    let path_width =
        (ui.available_width() - METRICS.explorer.header_refresh_width - gap - status_width)
            .max(1.0);
    let max_chars = approximate_char_capacity(path_width, theme::TYPE.supporting);
    let response = ui.add_sized(
        [path_width, METRICS.explorer.header_row_height],
        egui::Label::new(
            RichText::new(tail_elide(label, max_chars)).color(ui.visuals().weak_text_color()),
        )
        .truncate()
        .sense(Sense::click()),
    );
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe("explorer.workspace", &response);
    if let Some(status) = status {
        let (rect, indicator) = ui.allocate_exact_size(
            Vec2::new(WORKSPACE_STATUS_WIDTH, METRICS.explorer.header_row_height),
            Sense::hover(),
        );
        indicator
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, status.text));
        ui.painter().circle_filled(
            rect.center(),
            WORKSPACE_STATUS_RADIUS,
            status.tone.color(theme::palette(ui.ctx())),
        );
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe("explorer.overleaf_status", &indicator);
        native_hover_text(indicator, status.text);
    }
    response
}

#[derive(Clone, Copy)]
struct ExplorerFocusRects {
    frame: u64,
    sections: [Option<Rect>; ExplorerSection::ALL.len()],
}

fn explorer_focus_rects_id(context: &egui::Context) -> egui::Id {
    super::viewport_scoped_id(context, "explorer-focus-rects")
}

pub(super) fn focused_rendered_section(context: &egui::Context) -> Option<ExplorerSection> {
    let id = explorer_focus_rects_id(context);
    let rects = context.data(|data| data.get_temp::<ExplorerFocusRects>(id))?;
    if context.cumulative_frame_nr().saturating_sub(rects.frame) > 1 {
        return None;
    }
    ExplorerSection::ALL.into_iter().find(|section| {
        rects.sections[section.index()].is_some_and(|rect| theme::focus_is_inside(context, rect))
    })
}

pub(super) fn show(
    ui: &mut egui::Ui,
    input: Input<'_>,
    state: &mut ExplorerPanelState,
    drawing: &mut crate::handwriting::Drawing,
    mut show_git: impl FnMut(&mut egui::Ui) -> crate::git::view::Output,
) -> Output {
    let explorer_rect = ui.max_rect();
    let file_drag_hovered = !input.read_only
        && (super::file_drag_hovered_over(ui.ctx(), explorer_rect)
            || ui.ctx().data(|data| {
                data.get_temp::<bool>(egui::Id::new("qa-explorer-drop"))
                    .unwrap_or(false)
            }));
    if !input.read_only {
        offer_file_drop_target(
            ui,
            explorer_rect,
            FileDropTarget::Folder(input.root.to_owned()),
        );
    }
    let mut output = Output::default();
    theme::panel_header(ui, "workspace-header", |ui| {
        let response = workspace_header_label(ui, input.label, input.status);
        let hint = if input.status.is_some() {
            "Double-click to open the Overleaf manager"
        } else {
            "Double-click to choose a workspace folder"
        };
        let mut hover = format!("{}\n{hint}", input.root.display());
        if let Some(warning) = input.index.warning() {
            hover.push_str("\nSome Explorer entries could not be discovered.\n");
            hover.push_str(warning);
        }
        let response = native_hover_text(response, hover);
        if response.double_clicked() {
            output.change_root = true;
        }
        if response.secondary_clicked() {
            output.context_menu = Some(ContextMenu {
                anchor: response
                    .interact_pointer_pos()
                    .unwrap_or(response.rect.center()),
                path: input.root.to_owned(),
                is_file: false,
            });
        }
        let refresh_label = if input.status.is_some() {
            "Refresh Overleaf project"
        } else {
            "Refresh workspace files"
        };
        if icon_button(ui, UiIcon::Refresh, refresh_label).clicked() {
            output.refresh = true;
        }
    });

    // A tree row can be much wider than the pane. Keep the body width in a
    // clipped child UI so it becomes scrollable content instead of feeding
    // back into `PanelState` and growing the resizable explorer each frame.
    let mut content_ui = clipped_panel_content_ui(ui, "workspace-clipped-content");
    let ui = &mut content_ui;
    ui.spacing_mut().item_spacing.y = METRICS.explorer.section_gap;

    let snapshot = input.snapshot;
    let project_root = snapshot.map_or(input.root, |snapshot| snapshot.root.as_path());
    let preview_path = input.preview;
    let project_index = input.index;
    let find_node = |path: &Path| {
        snapshot.and_then(|snapshot| {
            path.strip_prefix(&snapshot.root)
                .ok()
                .and_then(|relative| snapshot.find(relative))
        })
    };
    let active = input
        .active
        .and_then(find_node)
        .map(|node| node.path.as_path());
    let preview = preview_path
        .and_then(find_node)
        .map(|node| node.path.as_path())
        .or(preview_path);
    let context = ui.ctx().clone();
    let normalized_queries: [String; ExplorerSection::ALL.len()] = std::array::from_fn(|index| {
        let section = ExplorerSection::ALL[index];
        let query = state.query(section).trim();
        if section == ExplorerSection::References && exact_reference_query(query).is_some() {
            query.to_owned()
        } else {
            normalize_explorer_query(query)
        }
    });
    let explorer_query = &normalized_queries[ExplorerSection::Files.index()];
    let filter_active = !explorer_query.is_empty();
    let mut section_defaults =
        std::array::from_fn(|index| ExplorerSection::ALL[index].default_open());
    let (search_focus, header_focus) = match state.take_focus_request() {
        Some(ExplorerFocusRequest::Search(section)) => (Some(section), None),
        Some(ExplorerFocusRequest::Header(section)) => (None, Some(section)),
        None => (None, None),
    };
    if let Some(section) = search_focus {
        set_explorer_section_open(ui, section.id(), true);
        section_defaults[section.index()] = true;
    }
    let git_in_explorer = input.git_visible;
    section_defaults[ExplorerSection::Git.index()] = git_in_explorer;
    if !git_in_explorer {
        // Keep the hidden section genuinely collapsed. Merely removing
        // it from the height budget still lets a persisted open state
        // render an empty body and consume a frame of layout.
        set_explorer_section_open(ui, "workspace-git", false);
    }
    if git_in_explorer && state.take_git_reveal() {
        // `CollapsingState` survives across frames, so a Git panel that
        // was previously closed can otherwise remain visually hidden when
        // the user opens Git from the command menu. Reveal it once, then
        // let the user control the section normally.
        set_explorer_section_open(ui, "workspace-git", true);
    }
    let mut open_sections = explorer_section_open_states(ui, section_defaults);
    if !git_in_explorer {
        // A persisted open state must not reserve space for a hidden Git
        // section after the panel has been closed.
        open_sections[ExplorerSection::Git.index()] = false;
    }
    let open_section_count = open_sections.iter().filter(|is_open| **is_open).count();
    let section_frame_height = theme::explorer_section_frame(ui.style())
        .total_margin()
        .sum()
        .y;
    let section_body_budget = available_explorer_section_body_height(
        ui.available_height(),
        open_section_count,
        section_frame_height,
    ) * open_section_count as f32;
    let section_layout_id = explorer_section_layout_id(ui);
    let mut section_layout = ui.ctx().data_mut(|data| {
        data.get_temp::<ExplorerSectionLayout>(section_layout_id)
            .unwrap_or_default()
    });
    let section_body_heights = section_layout.body_heights(open_sections, section_body_budget);
    let order = input.order;
    let section_action = show_explorer_sections(
        ui,
        ExplorerSectionsSpec {
            files_scroll_owner: egui::Id::new(project_root),
            order,
            defaults: section_defaults,
            heights: section_body_heights,
            open: open_sections,
            git_visible: git_in_explorer,
            maximized: state.maximized_section(git_in_explorer),
            searches: Some(state.take_queries()),
            search_focus,
            header_focus,
            active_search: state.active_search(),
        },
        |ui, section| match section {
            ExplorerSection::Files => {
                let file_matches = state.filter_workspace(snapshot, explorer_query);
                if let Some(snapshot) = &snapshot {
                    // A scan generation describes fresh filesystem data, not a
                    // new UI. Keeping it out of the identity preserves opened
                    // folders, selection, and the surrounding ScrollArea's
                    // offset when a file open triggers a background rescan.
                    let tree_id = workspace_tree_state_id(ui, &snapshot.root, filter_active);
                    let mut tree_state = TreeViewState::load(ui, tree_id).unwrap_or_default();
                    if let Some(matches) = &file_matches {
                        for directory in matches.directories() {
                            tree_state.set_openness(directory.clone(), true);
                        }
                    }
                    if let Some(selected) = state.selected_path() {
                        open_workspace_ancestors_for_path(
                            &mut tree_state,
                            &snapshot.root,
                            selected,
                        );
                    }
                    if let Some(selected) = state
                        .selected_path()
                        .or(active)
                        .filter(|path| path.starts_with(&snapshot.root))
                    {
                        // Keep the document shown in the editor selected so the
                        // entire explorer row gets the same kind of tint as the
                        // editor's active line. A completed file import may
                        // temporarily take priority until the user opens it.
                        tree_state.set_one_selected(selected.to_owned());
                    }
                    let tree = TreeView::new(tree_id)
                        .allow_multi_selection(false)
                        .allow_drag_and_drop(!input.read_only)
                        .fallback_context_menu(|ui, selected: &Vec<PathBuf>| {
                            let path = selected
                                .first()
                                .cloned()
                                .unwrap_or_else(|| input.root.to_owned());
                            let is_file = find_node(&path).is_some_and(WorkspaceNode::is_file);
                            let anchor = ui
                                .ctx()
                                .pointer_latest_pos()
                                .unwrap_or_else(|| ui.min_rect().left_top());
                            output.context_menu = Some(ContextMenu {
                                anchor,
                                path,
                                is_file,
                            });
                            ui.close();
                        });
                    let (_, actions) = ui
                        .scope(|ui| {
                            theme::apply_active_row_selection(ui);
                            tree.show_state(ui, &mut tree_state, |builder| {
                                add_workspace_nodes_with_access(
                                    builder,
                                    &snapshot.nodes,
                                    WorkspaceRows {
                                        active,
                                        preview,
                                        context: &context,
                                        matches: file_matches.as_deref(),
                                        git: input.statuses,
                                        read_only: input.read_only,
                                    },
                                );
                            })
                        })
                        .inner;
                    tree_state.store(ui, tree_id);
                    for action in actions {
                        match action {
                            TreeAction::MoveExternal(drop) if !input.read_only => {
                                if let Some(path) = drop.source.into_iter().find(|path| {
                                    find_node(path).is_some_and(WorkspaceNode::is_file)
                                }) {
                                    let id =
                                        super::viewport_scoped_id(ui.ctx(), "explorer-source-drop");
                                    ui.ctx().data_mut(|data| {
                                        data.insert_temp(id, (path, drop.position))
                                    });
                                }
                            }
                            TreeAction::SetSelected(selected) => {
                                state.set_focused_section(Some(ExplorerSection::Files));
                                if let Some(path) = selected.into_iter().next() {
                                    state.select_path(path);
                                } else {
                                    state.clear_selection();
                                }
                            }
                            TreeAction::Activate(activate) => {
                                let path = activate.selected.into_iter().find(|path| {
                                    find_node(path).is_some_and(WorkspaceNode::is_file)
                                });
                                if path.is_some() {
                                    state.clear_selection();
                                }
                                output.open = path;
                            }
                            _ => {}
                        }
                    }
                    if file_matches
                        .as_ref()
                        .is_some_and(|matches| matches.is_empty())
                    {
                        ui.label(RichText::new("No matching files").weak());
                    }
                } else {
                    ui.label(RichText::new("Loading workspace…").weak());
                }
                if let Some(error) = input.error {
                    ui.colored_label(error_color(ui.ctx()), error);
                }
            }
            ExplorerSection::DrawSymbol => {
                output.insert_symbol = drawing.show(ui, input.tex, input.handwriting);
            }
            ExplorerSection::Git => {
                output.git = Some(show_git(ui));
            }
            ExplorerSection::UndoHistory => {
                let outcome = undo_history::show(ui, input.history);
                output.history_target = outcome.restore;
                output.history_diff = outcome.compare;
                output.comparison_bottom = outcome.comparison_bottom;
                if outcome.focused {
                    state.set_focused_section(Some(section));
                }
            }
            _ => {
                let outcome = show_project_index_section(
                    ui,
                    section,
                    project_root,
                    project_index,
                    input.project_kind,
                    input.tex_labels,
                    &normalized_queries[section.index()],
                );
                output.packages |= outcome.open_package_manager;
                if outcome.tex_documentation.is_some() {
                    output.tex_documentation = outcome.tex_documentation;
                }
                if outcome.focused {
                    state.set_focused_section(Some(section));
                }
                if outcome.target.is_some() {
                    output.index_target = outcome.target;
                }
            }
        },
    );

    if let Some(searches) = section_action.searches {
        state.set_queries(searches);
    }
    state.set_active_search(section_action.focused_search);
    state.update_section_focus(
        section_action.focused_section,
        ui.input(|input| input.pointer.primary_pressed()),
        ui.ctx()
            .pointer_latest_pos()
            .is_some_and(|pointer| explorer_rect.contains(pointer)),
    );

    if let Some(section) = section_action.toggle_maximized {
        state.toggle_section_maximized(section);
        output.repaint = true;
    }
    let mut layout_changed = false;
    if let Some((section, delta)) = section_action.resize {
        let (resized, collapse) =
            section_layout.drag_after(open_sections, section_body_budget, order, section, delta);
        layout_changed = resized || delta.abs() > f32::EPSILON;
        if let Some(section) = collapse {
            set_explorer_section_open(ui, section.id(), false);
            output.repaint = true;
        }
    }
    if let Some(section) = section_action.resize_end {
        section_layout.end_drag(section);
        layout_changed = true;
    }
    if layout_changed {
        ui.ctx()
            .data_mut(|data| data.insert_temp(section_layout_id, section_layout));
        output.repaint = true;
    }

    if file_drag_hovered {
        paint_file_drop_hint(ui);
    }

    output
}

fn paint_file_drop_hint(ui: &egui::Ui) {
    let rect = ui.max_rect().intersect(ui.clip_rect()).shrink(1.0);
    if rect.width() <= 2.0 || rect.height() <= 2.0 {
        return;
    }
    let accent = theme::palette(ui.ctx()).accent;
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        theme::RADIUS.card as f32,
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 24),
    );
    painter.rect_stroke(
        rect,
        theme::RADIUS.card as f32,
        Stroke::new(2.0, accent),
        StrokeKind::Inside,
    );

    let text = painter.layout_no_wrap(
        "Drop to add file".into(),
        theme::supporting_font(),
        ui.visuals().strong_text_color(),
    );
    let banner = file_drop_hint_rect(rect, text.size());
    painter.rect_filled(banner, theme::RADIUS.card as f32, ui.visuals().panel_fill);
    painter.rect_stroke(
        banner,
        theme::RADIUS.card as f32,
        Stroke::new(1.5, accent),
        StrokeKind::Inside,
    );
    painter.with_clip_rect(banner).galley(
        banner.center() - text.size() * 0.5,
        text,
        ui.visuals().strong_text_color(),
    );
}

pub(super) fn file_drop_hint_rect(available: Rect, text_size: Vec2) -> Rect {
    Rect::from_center_size(
        available.center(),
        (text_size + Vec2::new(16.0, 12.0)).min(available.size()),
    )
}

#[cfg(test)]
pub(super) fn add_workspace_nodes(
    builder: &mut TreeViewBuilder<'_, PathBuf>,
    nodes: &[WorkspaceNode],
    active: Option<&Path>,
    preview: Option<&Path>,
    context: &egui::Context,
    matches: Option<&WorkspaceMatches>,
    git: &crate::git::editor::FileStatuses,
) {
    add_workspace_nodes_with_access(
        builder,
        nodes,
        WorkspaceRows {
            active,
            preview,
            context,
            matches,
            git,
            read_only: false,
        },
    );
}

#[derive(Clone, Copy)]
struct WorkspaceRows<'a> {
    active: Option<&'a Path>,
    preview: Option<&'a Path>,
    context: &'a egui::Context,
    matches: Option<&'a WorkspaceMatches>,
    git: &'a crate::git::editor::FileStatuses,
    read_only: bool,
}

fn add_workspace_nodes_with_access(
    builder: &mut TreeViewBuilder<'_, PathBuf>,
    nodes: &[WorkspaceNode],
    input: WorkspaceRows<'_>,
) {
    let WorkspaceRows {
        active,
        preview,
        context,
        matches,
        git,
        read_only,
    } = input;
    for node in nodes {
        if matches.is_some_and(|matches| !matches.contains(&node.path)) {
            continue;
        }
        let is_active = active.is_some_and(|path| path == node.path);
        let is_preview = preview.is_some_and(|path| path == node.path);
        let label = node.display_name().into_owned();
        let git_status = git.get(&node.path);
        if node.is_directory() {
            let color = workspace_entry_color(&node.path, true, false, context);
            let drop_directory = node.path.clone();
            let open = builder.node(
                NodeBuilder::dir(node.path.clone())
                    .drop_allowed(!read_only)
                    .default_open(active.is_some_and(|path| path.starts_with(&node.path)))
                    .closer(|ui, state| paint_tree_disclosure(ui, node, state))
                    .icon(|ui| paint_tree_icon(ui, true))
                    .label_ui(move |ui| {
                        let color = workspace_entry_resolved_color(
                            color,
                            is_active,
                            ui.visuals().strong_text_color(),
                        );
                        let text = RichText::new(&label).color(color);
                        let response = ui.add(workspace_entry_label(text, is_active));
                        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                        crate::desktop_test::observe(
                            &format!("explorer.folder.{}", node.relative_path.display()),
                            &response,
                        );
                        if !read_only {
                            offer_folder_row_drop(ui, response.rect, &drop_directory);
                        }
                    }),
            );
            if open {
                add_workspace_nodes_with_access(builder, &node.children, input);
            }
            builder.close_dir();
        } else if node.is_file() {
            let color = workspace_entry_color(&node.path, false, false, context);
            let hover_path = node.path.clone();
            let hover_kind = crate::document::preview_kind_for_path(&hover_path);
            builder.node(
                NodeBuilder::leaf(node.path.clone())
                    .icon(|ui| paint_filetype_icon(ui, &node.path))
                    .label_ui(move |ui| {
                        let row = ui.horizontal(|ui| {
                            let color = workspace_entry_resolved_color(
                                color,
                                is_active,
                                ui.visuals().strong_text_color(),
                            );
                            let text = RichText::new(&label).color(color);
                            ui.add(workspace_entry_label(text, is_active));
                            if let Some(status) = git_status {
                                ui.add(egui::Label::new(
                                    RichText::new(status.letter())
                                        .monospace()
                                        .strong()
                                        .color(status.color(context)),
                                ))
                                .on_hover_text(status.description());
                            }
                            if is_preview {
                                let blue = theme::palette(ui.ctx()).accent;
                                native_hover_text(
                                    static_icon(ui, UiIcon::Eye, blue),
                                    "Used for preview",
                                );
                            }
                        });
                        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                        crate::desktop_test::observe(
                            &format!("explorer.file.{}", node.relative_path.display()),
                            &row.response,
                        );
                        if !read_only && let Some(parent) = hover_path.parent() {
                            offer_folder_row_drop(ui, row.response.rect, parent);
                        }
                        if let Some(kind) = hover_kind {
                            let hover_rect =
                                workspace_asset_hover_rect(row.response.rect, ui.clip_rect());
                            let hover_response = ui.interact(
                                hover_rect,
                                ui.id().with(("asset-row-hover", &hover_path)),
                                Sense::hover(),
                            );
                            offer_asset_hover(
                                &hover_response,
                                hover_rect,
                                hover_path.clone(),
                                kind,
                                TooltipPlacement::Right,
                            );
                        }
                    }),
            );
        } else if node.is_symlink() {
            let color = workspace_entry_color(&node.path, false, true, context);
            builder.node(
                NodeBuilder::leaf(node.path.clone())
                    .icon(|ui| paint_filetype_icon(ui, &node.path))
                    .label_ui(move |ui| {
                        let color = workspace_entry_resolved_color(
                            color,
                            is_active,
                            ui.visuals().strong_text_color(),
                        );
                        let text = RichText::new(format!("{label} (link)")).color(color);
                        ui.add(workspace_entry_label(text, is_active));
                    }),
            );
        }
    }
}

pub(super) fn normalize_explorer_query(query: &str) -> String {
    query.trim().to_lowercase()
}

pub(super) fn explorer_text_matches_query(text: &str, normalized_query: &str) -> bool {
    normalized_query.is_empty() || text.to_lowercase().contains(normalized_query)
}

pub(super) fn explorer_path_matches_query(path: &Path, normalized_query: &str) -> bool {
    explorer_text_matches_query(&path.to_string_lossy(), normalized_query)
}

#[cfg(test)]
pub(super) fn workspace_node_self_matches_query(
    node: &WorkspaceNode,
    normalized_query: &str,
) -> bool {
    explorer_text_matches_query(&node.display_name(), normalized_query)
        || explorer_path_matches_query(&node.relative_path, normalized_query)
}

#[cfg(test)]
pub(super) fn workspace_node_matches_query(node: &WorkspaceNode, normalized_query: &str) -> bool {
    workspace_node_self_matches_query(node, normalized_query)
        || node
            .children
            .iter()
            .any(|child| workspace_node_matches_query(child, normalized_query))
}

/// Keep a selected imported file visible after its destination appears in a
/// refreshed workspace snapshot. The tree view does not know parent paths, so
/// derive and open them from the workspace root.
pub(super) fn open_workspace_ancestors_for_path(
    state: &mut TreeViewState<PathBuf>,
    root: &Path,
    path: &Path,
) {
    if !path.starts_with(root) {
        return;
    }
    let mut ancestor = path.parent();
    while let Some(directory) = ancestor {
        if directory == root {
            break;
        }
        state.set_openness(directory.to_owned(), true);
        ancestor = directory.parent();
    }
}

pub(super) fn outline_entry_matches_query(
    entry: &crate::project_index::OutlineEntry,
    normalized_query: &str,
) -> bool {
    explorer_text_matches_query(&entry.title, normalized_query)
        || explorer_path_matches_query(&entry.path, normalized_query)
        || explorer_text_matches_query(&entry.line.to_string(), normalized_query)
}

pub(super) fn symbol_entry_matches_query(
    entry: &crate::project_index::SymbolEntry,
    normalized_query: &str,
) -> bool {
    explorer_text_matches_query(&entry.name, normalized_query)
        || explorer_text_matches_query(entry.kind.label(), normalized_query)
        || explorer_path_matches_query(&entry.path, normalized_query)
        || explorer_text_matches_query(&entry.line.to_string(), normalized_query)
}

pub(super) fn reference_entry_matches_query(
    entry: &crate::project_index::ReferenceEntry,
    normalized_query: &str,
) -> bool {
    explorer_text_matches_query(&entry.label, normalized_query)
        || explorer_path_matches_query(&entry.path, normalized_query)
        || explorer_text_matches_query(&entry.line.to_string(), normalized_query)
}

fn exact_reference_query(query: &str) -> Option<&str> {
    query.strip_prefix('=').filter(|key| !key.is_empty())
}

pub(super) fn workspace_entry_label(text: RichText, is_active: bool) -> egui::Label {
    let text = if is_active {
        // Emphasize weight, not size: Explorer inherits its local UI text
        // size, which need not match the editor's content-font size.
        text.family(theme::strong_ui_font().family).strong()
    } else {
        text
    };
    theme::nonselectable_label(text)
}

pub(super) fn workspace_asset_hover_rect(row: Rect, visible_panel: Rect) -> Rect {
    Rect::from_min_max(
        row.left_top(),
        Pos2::new(visible_panel.right().max(row.left()), row.bottom()),
    )
}

pub(super) fn workspace_entry_resolved_color(
    category_color: Color32,
    is_active: bool,
    strong_text_color: Color32,
) -> Color32 {
    if is_active {
        strong_text_color
    } else {
        category_color
    }
}

pub(super) fn workspace_entry_color(
    path: &Path,
    directory: bool,
    symlink: bool,
    context: &egui::Context,
) -> Color32 {
    if directory {
        return theme::palette(context).accent;
    }
    if symlink {
        return theme::syntax_palette(context).comment;
    }
    let syntax = theme::syntax_palette(context);
    let extension = path.extension().and_then(|extension| extension.to_str());
    if extension_matches(extension, &["typ"]) || crate::document::is_tex_path(path) {
        return syntax.keyword;
    }
    if extension_matches(
        extension,
        &[
            "pdf", "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tif", "tiff",
        ],
    ) {
        return theme::palette(context).info;
    }
    if extension_matches(
        extension,
        &[
            "txt", "md", "markdown", "json", "jsonc", "toml", "yaml", "yml", "xml", "html", "htm",
            "css", "scss", "js", "jsx", "ts", "tsx", "rs", "py", "rb", "go", "java", "c", "h",
            "cc", "cpp", "hpp", "sh", "bash", "zsh", "fish", "sql", "csv", "tsv", "ini", "cfg",
            "conf", "log", "bib",
        ],
    ) {
        return syntax.plain;
    }
    syntax.comment
}

pub(super) fn extension_matches(extension: Option<&str>, expected: &[&str]) -> bool {
    extension.is_some_and(|extension| {
        expected
            .iter()
            .any(|candidate| extension.eq_ignore_ascii_case(candidate))
    })
}

pub(super) const EXPLORER_SECTION_MIN_BODY_HEIGHT: f32 = 44.0;
pub(super) const EXPLORER_SECTION_RESIZE_HANDLE_HEIGHT: f32 = 5.0;
pub(super) const EXPLORER_SECTION_COLLAPSE_OVERSHOOT: f32 = 28.0;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ExplorerSectionLayout {
    pub(super) weights: [f32; ExplorerSection::ALL.len()],
    overshoot: [f32; ExplorerSection::ALL.len()],
}

impl Default for ExplorerSectionLayout {
    fn default() -> Self {
        Self {
            weights: [1.0; ExplorerSection::ALL.len()],
            overshoot: [0.0; ExplorerSection::ALL.len()],
        }
    }
}

impl ExplorerSectionLayout {
    pub(super) fn body_heights(
        &self,
        open: [bool; ExplorerSection::ALL.len()],
        available: f32,
    ) -> [f32; ExplorerSection::ALL.len()] {
        let mut heights = [0.0; ExplorerSection::ALL.len()];
        let open_count = open.iter().filter(|is_open| **is_open).count();
        if open_count == 0 {
            return heights;
        }

        let available = available.max(0.0);
        let minimum = EXPLORER_SECTION_MIN_BODY_HEIGHT.min(available / open_count as f32);
        let remainder = (available - minimum * open_count as f32).max(0.0);
        let weight_sum = self
            .weights
            .iter()
            .zip(open)
            .filter_map(|(weight, is_open)| {
                is_open.then_some(if weight.is_finite() && *weight > 0.0 {
                    *weight
                } else {
                    1.0
                })
            })
            .sum::<f32>()
            .max(f32::EPSILON);

        for (index, is_open) in open.into_iter().enumerate() {
            if is_open {
                let weight = self.weights[index];
                let weight = if weight.is_finite() && weight > 0.0 {
                    weight
                } else {
                    1.0
                };
                heights[index] = minimum + remainder * weight / weight_sum;
            }
        }
        heights
    }

    pub(super) fn resize_after(
        &mut self,
        open: [bool; ExplorerSection::ALL.len()],
        available: f32,
        order: ExplorerOrder,
        upper: ExplorerSection,
        requested_delta: f32,
    ) -> bool {
        if !requested_delta.is_finite() || requested_delta.abs() <= f32::EPSILON {
            return false;
        }
        let Some(lower) = order.next_open(open, upper) else {
            return false;
        };
        let upper_index = upper.index();
        let lower_index = lower.index();
        let mut heights = self.body_heights(open, available);
        let open_count = open.iter().filter(|is_open| **is_open).count();
        let minimum =
            EXPLORER_SECTION_MIN_BODY_HEIGHT.min(available.max(0.0) / open_count.max(1) as f32);
        let applied_delta = requested_delta.clamp(
            minimum - heights[upper_index],
            heights[lower_index] - minimum,
        );
        if applied_delta.abs() <= f32::EPSILON {
            return false;
        }
        heights[upper_index] += applied_delta;
        heights[lower_index] -= applied_delta;

        // Store relative preferences. Recomputing from these weights lets the
        // split scale with the panel while retaining the user's proportions.
        for (index, is_open) in open.into_iter().enumerate() {
            if is_open {
                self.weights[index] = (heights[index] - minimum).max(f32::EPSILON);
            }
        }
        true
    }

    pub(super) fn drag_after(
        &mut self,
        open: [bool; ExplorerSection::ALL.len()],
        available: f32,
        order: ExplorerOrder,
        upper: ExplorerSection,
        delta: f32,
    ) -> (bool, Option<ExplorerSection>) {
        let before = self.body_heights(open, available);
        let resized = self.resize_after(open, available, order, upper, delta);
        let applied = self.body_heights(open, available)[upper.index()] - before[upper.index()];
        let remaining = delta - applied;
        let overshoot = &mut self.overshoot[upper.index()];
        if remaining.signum() != overshoot.signum() {
            *overshoot = 0.0;
        }
        *overshoot += remaining;
        let collapse = if *overshoot <= -EXPLORER_SECTION_COLLAPSE_OVERSHOOT {
            Some(upper)
        } else if *overshoot >= EXPLORER_SECTION_COLLAPSE_OVERSHOOT {
            order.next_open(open, upper)
        } else {
            None
        };
        if collapse.is_some() {
            *overshoot = 0.0;
        }
        (resized, collapse)
    }

    pub(super) fn end_drag(&mut self, section: ExplorerSection) {
        self.overshoot[section.index()] = 0.0;
    }
}

pub(super) fn explorer_section_open_states(
    ui: &egui::Ui,
    defaults: [bool; ExplorerSection::ALL.len()],
) -> [bool; ExplorerSection::ALL.len()] {
    std::array::from_fn(|index| {
        let id_salt = ExplorerSection::ALL[index].id();
        egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            explorer_section_state_id(ui, id_salt),
            defaults[index],
        )
        .is_open()
    })
}

pub(super) fn git_command_opens_explorer(git_visible: bool) -> bool {
    !git_visible
}

pub(super) fn set_explorer_section_open(ui: &egui::Ui, id_salt: &'static str, open: bool) {
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        explorer_section_state_id(ui, id_salt),
        open,
    );
    if state.is_open() != open {
        state.set_open(open);
        state.store(ui.ctx());
    }
}

pub(super) fn explorer_section_layout_id(ui: &egui::Ui) -> egui::Id {
    ui.make_persistent_id("explorer-section-layout")
}

pub(super) fn explorer_section_state_id(ui: &egui::Ui, id_salt: &'static str) -> egui::Id {
    ui.make_persistent_id(("explorer-section", id_salt, false))
}

pub(super) fn workspace_tree_state_id(ui: &egui::Ui, root: &Path, filtered: bool) -> egui::Id {
    ui.make_persistent_id(("workspace-tree", root, filtered))
}

#[cfg(test)]
pub(super) fn explorer_section_body_height(ui: &egui::Ui) -> f32 {
    let defaults = std::array::from_fn(|index| ExplorerSection::ALL[index].default_open());
    let open_sections = explorer_section_open_states(ui, defaults)
        .into_iter()
        .filter(|is_open| *is_open)
        .count();
    let frame_height = theme::explorer_section_frame(ui.style())
        .total_margin()
        .sum()
        .y;
    available_explorer_section_body_height(ui.available_height(), open_sections, frame_height)
}

pub(super) fn available_explorer_section_body_height(
    available_height: f32,
    open_sections: usize,
    frame_height: f32,
) -> f32 {
    if open_sections == 0 {
        return 0.0;
    }
    let section_count = ExplorerSection::ALL.len() as f32;
    let reserved_headers = section_count * (METRICS.explorer.section_header_height + frame_height);
    let reserved_gaps = (section_count - 1.0).max(0.0) * METRICS.explorer.section_gap;
    ((available_height - reserved_headers - reserved_gaps) / open_sections as f32).max(0.0)
}

#[cfg(test)]
pub(super) fn explorer_section(
    ui: &mut egui::Ui,
    id_salt: &'static str,
    title: &'static str,
    default_open: bool,
    body_height: f32,
    add_body: impl FnOnce(&mut egui::Ui),
) {
    let _ = explorer_section_resizable(
        ui,
        ExplorerSectionRenderSpec {
            scroll_owner: None,
            id_salt,
            title,
            default_open,
            body_height,
            show_resize_handle: false,
            maximized: false,
            search: None,
            focus_search: false,
            focus_header: false,
            active_search: false,
        },
        add_body,
    );
}

pub(super) struct ExplorerSectionsSpec {
    pub(super) files_scroll_owner: egui::Id,
    pub(super) order: ExplorerOrder,
    pub(super) defaults: [bool; ExplorerSection::ALL.len()],
    pub(super) heights: [f32; ExplorerSection::ALL.len()],
    pub(super) open: [bool; ExplorerSection::ALL.len()],
    pub(super) git_visible: bool,
    pub(super) maximized: Option<ExplorerSection>,
    pub(super) searches: Option<[String; ExplorerSection::ALL.len()]>,
    pub(super) search_focus: Option<ExplorerSection>,
    pub(super) header_focus: Option<ExplorerSection>,
    pub(super) active_search: Option<ExplorerSection>,
}

#[derive(Default)]
pub(super) struct ExplorerSectionsOutput {
    pub(super) resize: Option<(ExplorerSection, f32)>,
    pub(super) resize_end: Option<ExplorerSection>,
    pub(super) toggle_maximized: Option<ExplorerSection>,
    pub(super) searches: Option<[String; ExplorerSection::ALL.len()]>,
    pub(super) focused_search: Option<ExplorerSection>,
    pub(super) focused_section: Option<ExplorerSection>,
}

pub(super) fn show_explorer_sections(
    ui: &mut egui::Ui,
    mut spec: ExplorerSectionsSpec,
    mut add_body: impl FnMut(&mut egui::Ui, ExplorerSection),
) -> ExplorerSectionsOutput {
    let mut output = ExplorerSectionsOutput::default();
    let mut section_edges = [(Rect::NOTHING, false, None, false); ExplorerSection::ALL.len()];
    let mut focus_rects = [None; ExplorerSection::ALL.len()];
    let mut visible_sections = 0;
    for section in spec.order.sections() {
        if (section == ExplorerSection::Git && !spec.git_visible)
            || spec.maximized.is_some_and(|maximized| maximized != section)
        {
            continue;
        }
        let index = section.index();
        let maximized = spec.maximized == Some(section);
        let rendered = explorer_section_resizable(
            ui,
            ExplorerSectionRenderSpec {
                scroll_owner: (section == ExplorerSection::Files)
                    .then_some(spec.files_scroll_owner),
                id_salt: section.id(),
                title: section.title(),
                default_open: spec.defaults[index],
                body_height: if maximized {
                    (ui.available_height()
                        - METRICS.explorer.section_header_height
                        - theme::explorer_section_frame(ui.style())
                            .total_margin()
                            .sum()
                            .y)
                        .max(0.0)
                } else {
                    spec.heights[index]
                },
                show_resize_handle: !maximized
                    && spec.order.next_open(spec.open, section).is_some(),
                maximized,
                search: if section.searchable() {
                    spec.searches.as_mut().map(|queries| &mut queries[index])
                } else {
                    None
                },
                focus_search: spec.search_focus == Some(section),
                focus_header: spec.header_focus == Some(section),
                active_search: spec.active_search == Some(section),
            },
            |ui| add_body(ui, section),
        );
        if rendered.resize_delta.abs() > f32::EPSILON {
            output.resize = Some((section, rendered.resize_delta));
        }
        if rendered.resize_stopped {
            output.resize_end = Some(section);
        }
        if rendered.toggle_maximized {
            output.toggle_maximized = Some(section);
        }
        if rendered.search_focused {
            output.focused_search = Some(section);
            output.focused_section = Some(section);
        }
        if rendered.section_clicked {
            output.focused_section = Some(section);
        }
        if let Some(rect) = rendered.frame_rect {
            focus_rects[index] = Some(rect);
            section_edges[visible_sections] = (
                rect,
                rendered.resize_active,
                rendered.interaction_stroke,
                rendered.resize_handle_visible,
            );
            visible_sections += 1;
        }
    }
    // Draw after the fills so each shared edge has one visible rule, even
    // when the next section is collapsed or the order has changed.
    for pair in section_edges[..visible_sections].windows(2) {
        let highlight = pair[0].1;
        let stroke = if highlight {
            Stroke::new(1.5, ui.visuals().widgets.hovered.fg_stroke.color)
        } else {
            ui.visuals().widgets.noninteractive.bg_stroke
        };
        let divider = explorer_section_divider(pair[0].0, pair[1].0);
        ui.painter().line_segment(divider, stroke);
        if pair[0].3 {
            super::panel_handles::paint(
                ui,
                divider[0].lerp(divider[1], 0.5),
                true,
                egui::emath::Rangef::new(divider[0].x, divider[1].x),
                highlight.then_some(stroke),
            );
        }
    }
    // Paint interaction borders last so a shared divider cannot cover the
    // focused section's top edge. These strokes consume no layout space.
    for &(rect, _, stroke, _) in &section_edges[..visible_sections] {
        if let Some(stroke) = stroke {
            ui.painter()
                .rect_stroke(rect, 0.0, stroke, StrokeKind::Inside);
        }
    }
    let id = explorer_focus_rects_id(ui.ctx());
    let frame = ui.ctx().cumulative_frame_nr();
    ui.ctx().data_mut(|data| {
        data.insert_temp(
            id,
            ExplorerFocusRects {
                frame,
                sections: focus_rects,
            },
        );
    });
    output.searches = spec.searches;
    output
}

fn explorer_section_divider(upper: Rect, lower: Rect) -> [Pos2; 2] {
    let y = lower.top();
    [
        Pos2::new(upper.left().min(lower.left()), y),
        Pos2::new(upper.right().max(lower.right()), y),
    ]
}

#[cfg(test)]
#[test]
fn explorer_header_focus_preserves_collapse_and_tracks_actual_keyboard_owner() {
    use egui_kittest::{Harness, kittest::Queryable as _};

    #[derive(Default)]
    struct State {
        target: Option<ExplorerSection>,
        request_outside: bool,
        focused: Option<ExplorerSection>,
    }

    let mut harness = Harness::builder()
        .with_size(Vec2::new(400.0, 600.0))
        .build_ui_state(
            |ui, state: &mut State| {
                let closed = [false; ExplorerSection::ALL.len()];
                show_explorer_sections(
                    ui,
                    ExplorerSectionsSpec {
                        files_scroll_owner: egui::Id::new("focus-regression-workspace"),
                        order: ExplorerOrder::default(),
                        defaults: closed,
                        heights: [50.0; ExplorerSection::ALL.len()],
                        open: closed,
                        git_visible: true,
                        maximized: None,
                        searches: None,
                        search_focus: None,
                        header_focus: state.target.take(),
                        active_search: None,
                    },
                    |ui, section| {
                        ui.label(format!("{} body", section.title()));
                    },
                );
                let outside = ui.button("Outside Explorer");
                if std::mem::take(&mut state.request_outside) {
                    outside.request_focus();
                }
                state.focused = focused_rendered_section(ui.ctx());
            },
            State::default(),
        );
    harness.run();
    harness.state_mut().target = Some(ExplorerSection::Tags);
    harness.run();
    assert!(harness.get_by_label("Labels").is_focused());
    assert!(harness.query_by_label("Labels body").is_none());
    assert_eq!(harness.state().focused, Some(ExplorerSection::Tags));
    harness.state_mut().request_outside = true;
    harness.run();
    assert!(harness.get_by_label("Outside Explorer").is_focused());
    assert_eq!(harness.state().focused, None);
}

#[cfg(test)]
#[test]
fn explorer_dividers_only_span_shared_edges() {
    let sections = [
        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(200.0, 40.0)),
        Rect::from_min_max(Pos2::new(0.0, 40.0), Pos2::new(200.0, 90.0)),
        Rect::from_min_max(Pos2::new(0.0, 90.0), Pos2::new(200.0, 130.0)),
    ];
    let dividers: Vec<_> = sections
        .windows(2)
        .map(|pair| explorer_section_divider(pair[0], pair[1]))
        .collect();
    assert_eq!(dividers.len(), 2);
    assert_eq!(dividers[0], [Pos2::new(0.0, 40.0), Pos2::new(200.0, 40.0)]);
    assert_eq!(dividers[1], [Pos2::new(0.0, 90.0), Pos2::new(200.0, 90.0)]);
}

#[cfg(test)]
#[test]
fn collapsed_explorer_sections_have_no_resize_grip() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let mut harness = Harness::builder().build_ui_state(
        |ui, visible: &mut bool| {
            *visible = explorer_section_resizable(
                ui,
                ExplorerSectionRenderSpec {
                    scroll_owner: None,
                    id_salt: "grip-regression",
                    title: "Files",
                    default_open: true,
                    body_height: 140.0,
                    show_resize_handle: true,
                    maximized: false,
                    search: None,
                    focus_search: false,
                    focus_header: false,
                    active_search: false,
                },
                |ui| {
                    ui.label("A file");
                },
            )
            .resize_handle_visible;
        },
        false,
    );
    harness.run();
    assert!(*harness.state());
    harness.get_by_label("Files").click();
    harness.run();
    assert!(!*harness.state());
    harness.get_by_label("Files").click();
    harness.run();
    assert!(*harness.state());
}

#[cfg(test)]
#[test]
fn quiet_explorer_header_actions_preserve_panel_geometry_and_collapse_state() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    let mut harness = Harness::builder().build_ui_state(
        |ui, state: &mut (Rect, usize)| {
            let output = explorer_section_resizable(
                ui,
                ExplorerSectionRenderSpec {
                    scroll_owner: None,
                    id_salt: "quiet-header-regression",
                    title: "Files",
                    default_open: true,
                    body_height: 140.0,
                    show_resize_handle: true,
                    maximized: false,
                    search: None,
                    focus_search: false,
                    focus_header: false,
                    active_search: false,
                },
                |ui| {
                    ui.label("A file");
                },
            );
            state.0 = output.frame_rect.unwrap();
            if output.toggle_maximized {
                state.1 += 1;
            }
        },
        (Rect::NOTHING, 0),
    );
    harness.run();
    let panel = harness.state().0;
    let action = harness.get_by_label("Maximize Files section").rect();
    assert_eq!(
        action.size(),
        Vec2::splat(METRICS.explorer.section_header_height)
    );
    harness.hover_at(action.center());
    harness.run();
    assert_eq!(harness.state().0, panel);
    assert_eq!(
        harness.get_by_label("Maximize Files section").rect(),
        action
    );
    harness.get_by_label("Maximize Files section").click();
    harness.run();
    assert_eq!(harness.state().1, 1);
    harness.get_by_label("A file");
    assert_eq!(harness.state().0, panel);
}

#[cfg(test)]
#[test]
fn explorer_search_initial_offset_does_not_reset_wheel_scrolling() {
    use egui_kittest::{Harness, kittest::Queryable as _};
    #[derive(Default)]
    struct State {
        query: String,
        offset: f32,
    }
    let mut harness = Harness::builder()
        .with_size(Vec2::new(320.0, 250.0))
        .build_ui_state(
            |ui, state: &mut State| {
                let rendered = explorer_section_resizable(
                    ui,
                    ExplorerSectionRenderSpec {
                        scroll_owner: None,
                        id_salt: "wheel-regression",
                        title: "Files",
                        default_open: true,
                        body_height: 140.0,
                        show_resize_handle: false,
                        maximized: false,
                        search: Some(&mut state.query),
                        focus_search: false,
                        focus_header: false,
                        active_search: false,
                    },
                    |ui| {
                        for index in 0..50 {
                            ui.label(format!("file {index}"));
                        }
                    },
                );
                state.offset = rendered.scroll_offset.unwrap();
            },
            State::default(),
        );
    harness.run();
    let initial = harness.state().offset;
    assert!(initial > 0.0, "the empty search row starts above the list");
    harness.get_by_label("file 0").hover();
    harness.input_mut().events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -160.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(4);
    assert!(harness.state().offset > initial + 20.0);
    harness.run_steps(8);
    assert!(harness.state().offset > initial + 20.0);

    harness.state_mut().query = "file".into();
    harness.run_steps(2);
    let sticky_initial = harness.state().offset;
    harness.get_by_label("file 0").hover();
    harness.input_mut().events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -160.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(4);
    assert!(harness.state().offset > sticky_initial + 20.0);
    harness.run_steps(8);
    assert!(harness.state().offset > sticky_initial + 20.0);
}

pub(super) struct ExplorerSectionRenderSpec<'a> {
    pub(super) id_salt: &'static str,
    pub(super) scroll_owner: Option<egui::Id>,
    pub(super) title: &'static str,
    pub(super) default_open: bool,
    pub(super) body_height: f32,
    pub(super) show_resize_handle: bool,
    pub(super) maximized: bool,
    pub(super) search: Option<&'a mut String>,
    pub(super) focus_search: bool,
    pub(super) focus_header: bool,
    pub(super) active_search: bool,
}

#[derive(Default)]
pub(super) struct ExplorerSectionRenderOutput {
    pub(super) resize_delta: f32,
    pub(super) resize_stopped: bool,
    pub(super) toggle_maximized: bool,
    pub(super) search_focused: bool,
    pub(super) section_clicked: bool,
    pub(super) frame_rect: Option<Rect>,
    pub(super) interaction_stroke: Option<Stroke>,
    pub(super) resize_active: bool,
    pub(super) resize_handle_visible: bool,
    #[cfg(test)]
    pub(super) scroll_offset: Option<f32>,
}

fn explorer_section_search(
    ui: &mut egui::Ui,
    section: &'static str,
    query: &mut String,
    focus: bool,
) -> bool {
    let clear_width = if query.is_empty() {
        0.0
    } else {
        METRICS.explorer.header_row_height + ui.spacing().item_spacing.x
    };
    let mut focused = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let label = format!("Find in {section}");
        let response = ui.add_sized(
            [
                (ui.available_width() - clear_width).max(1.0),
                METRICS.explorer.header_row_height,
            ],
            egui::TextEdit::singleline(query)
                .id(egui::Id::new((
                    "explorer-section-search",
                    ui.ctx().viewport_id(),
                    section,
                )))
                .hint_text(label.clone()),
        );
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_label(label));
        if focus {
            response.request_focus();
        }
        focused = response.has_focus() || focus;
        if !query.is_empty()
            && quiet_square_icon_button(
                ui,
                UiIcon::Close,
                "Clear search",
                METRICS.explorer.header_row_height,
                false,
            )
            .clicked()
        {
            query.clear();
            response.request_focus();
            focused = true;
        }
    });
    focused
}

pub(super) fn explorer_section_resizable(
    ui: &mut egui::Ui,
    mut spec: ExplorerSectionRenderSpec<'_>,
    add_body: impl FnOnce(&mut egui::Ui),
) -> ExplorerSectionRenderOutput {
    let state_id = explorer_section_state_id(ui, spec.id_salt);
    let state_id = if spec.maximized {
        state_id.with("maximized")
    } else {
        state_id
    };
    let state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        state_id,
        spec.maximized || spec.default_open,
    );
    let mut output = ExplorerSectionRenderOutput::default();
    let mut header_has_focus_target = false;
    let frame = theme::explorer_section_frame(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width().max(0.0));
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut title_clicked = false;
        let mut header = state.show_header(ui, |ui| {
            let response = ui.add_sized(
                [
                    (ui.available_width()
                        - METRICS.explorer.section_header_height
                        - ui.spacing().item_spacing.x)
                        .max(0.0),
                    METRICS.explorer.section_header_height,
                ],
                egui::Button::new((RichText::new(spec.title), egui::Atom::grow())).frame(false),
            );
            if spec.focus_header && response.interact_rect.is_positive() {
                response.request_focus();
                header_has_focus_target = true;
            }
            title_clicked = response.clicked();
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            if ui.is_rect_visible(response.rect) {
                crate::desktop_test::observe(
                    &format!("explorer.section.{}", spec.title),
                    &response,
                );
            }
            output.section_clicked |= response.has_focus();
            let (icon, verb) = if spec.maximized {
                (UiIcon::Restore, "Restore")
            } else {
                (UiIcon::Maximize, "Maximize")
            };
            let label = format!("{verb} {} section", spec.title);
            let maximize = native_hover_text(
                quiet_square_icon_button(
                    ui,
                    icon,
                    &label,
                    METRICS.explorer.section_header_height,
                    spec.maximized,
                ),
                &label,
            );
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            if ui.is_rect_visible(maximize.rect) {
                crate::desktop_test::observe(
                    &format!("explorer.maximize.{}", spec.title),
                    &maximize,
                );
            }
            output.toggle_maximized = maximize.clicked();
            output.section_clicked |= maximize.has_focus();
        });
        if spec.maximized {
            // Maximize is temporary: never write the normal collapsed state.
            header.set_open(true);
        } else if title_clicked {
            header.toggle();
        }
        header.body_unindented(|ui| {
            let handle_height = if spec.show_resize_handle {
                EXPLORER_SECTION_RESIZE_HANDLE_HEIGHT.min(spec.body_height.max(0.0))
            } else {
                0.0
            };
            let sticky_search = spec.search.as_ref().is_some_and(|query| !query.is_empty())
                || spec.focus_search
                || spec.active_search;
            let search_height = if spec.search.is_some() {
                METRICS.explorer.header_row_height + ui.spacing().item_spacing.y
            } else {
                0.0
            };
            if sticky_search && let Some(query) = spec.search.as_deref_mut() {
                let fill = ui.visuals().panel_fill;
                egui::Frame::new().fill(fill).show(ui, |ui| {
                    output.search_focused =
                        explorer_section_search(ui, spec.title, query, spec.focus_search);
                });
            }
            // File scroll belongs to its workspace, while section collapse and
            // layout remain stable. A newly opened project must not inherit a
            // previous project's offset or kinetic scrolling target.
            let scroll_salt = ("section-search-scroll", spec.id_salt, spec.scroll_owner);
            // ScrollArea hashes its salt before combining it with the Ui id.
            // Use the same id here or every frame looks like the first one
            // and vertical_scroll_offset fights native wheel/drag input.
            let scroll_id = ui.make_persistent_id(egui::IdSalt::new(scroll_salt));
            let first_scroll = egui::scroll_area::State::load(ui.ctx(), scroll_id).is_none();
            let sticky_id = scroll_id.with("sticky-search");
            let was_sticky = ui
                .ctx()
                .data(|data| data.get_temp::<bool>(sticky_id).unwrap_or(false));
            let scroll_height = (spec.body_height
                - handle_height
                - if sticky_search { search_height } else { 0.0 })
            .max(0.0);
            let mut scroll = egui::ScrollArea::both()
                .id_salt(scroll_salt)
                .max_width(ui.available_width().max(0.0))
                .max_height(scroll_height)
                .min_scrolled_width(0.0)
                .min_scrolled_height(0.0)
                .auto_shrink([false, false]);
            if spec.search.is_some() && (first_scroll || sticky_search != was_sticky) {
                scroll =
                    scroll.vertical_scroll_offset(if sticky_search { 0.0 } else { search_height });
            }
            ui.ctx()
                .data_mut(|data| data.insert_temp(sticky_id, sticky_search));
            let scroll_output = scroll.show(ui, |ui| {
                let content_top = ui.cursor().top();
                if !sticky_search && let Some(query) = spec.search.as_deref_mut() {
                    // Reserve before advancing the cursor: set_min_height is
                    // relative to it. Reserving after the search creates an
                    // extra empty row that can scroll a tiny list out of view.
                    ui.set_min_height(scroll_height + search_height);
                    output.search_focused = explorer_section_search(ui, spec.title, query, false);
                }
                add_body(ui);
                let occupied = ui.cursor().top() - content_top;
                let hidden_search = if !sticky_search && spec.search.is_some() {
                    search_height
                } else {
                    0.0
                };
                if spec.title == "Files" && occupied > scroll_height + hidden_search {
                    // The horizontal scrollbar floats over the content. Let
                    // the last file scroll entirely above its hit rectangle.
                    ui.add_space(ui.spacing().scroll.bar_width + theme::SPACE.content);
                }
            });
            debug_assert_eq!(scroll_output.id, scroll_id);
            #[cfg(test)]
            {
                output.scroll_offset = Some(scroll_output.state.offset.y);
            }
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::observe_scroll(
                spec.title,
                ui.ctx(),
                scroll_output.inner_rect,
                scroll_output.content_size.y,
                scroll_output.state.offset.y,
                sticky_search,
            );
            #[cfg(not(all(feature = "desktop-ui-tests", target_os = "macos")))]
            let _ = scroll_output;
            if handle_height > 0.0 {
                output.resize_handle_visible = true;
                let (_, response) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width().max(0.0), handle_height),
                    Sense::drag(),
                );
                let response = response.on_hover_cursor(egui::CursorIcon::ResizeVertical);
                output.resize_active = response.hovered() || response.dragged();
                output.resize_delta = response.drag_delta().y;
                output.resize_stopped = response.drag_stopped();
            }
        });
    });
    let rect = frame.response.rect;
    let hovered = ui.rect_contains_pointer(rect);
    let panel = ui.interact(
        rect,
        state_id.with("focus"),
        Sense::focusable_noninteractive(),
    );
    if spec.focus_header && !header_has_focus_target {
        panel.request_focus();
    }
    if hovered && ui.input(|input| input.pointer.primary_pressed()) {
        output.section_clicked = true;
        // Keep focus in a clicked search field or button; blank panel space
        // gets its own keyboard owner so Cmd+F works there too.
        if !theme::focus_is_inside(ui.ctx(), rect) {
            panel.request_focus();
        }
    }
    let focused = theme::focus_is_inside(ui.ctx(), rect);
    output.section_clicked |= focused;
    output.interaction_stroke = theme::panel_interaction_stroke(ui.visuals(), hovered, focused);
    output.frame_rect = Some(frame.response.rect);
    output
}

#[derive(Default)]
pub(super) struct ExplorerProjectSectionOutcome {
    pub(super) open_package_manager: bool,
    pub(super) tex_documentation: Option<String>,
    pub(super) target: Option<(PathBuf, usize)>,
    pub(super) focused: bool,
}

pub(super) fn show_project_index_section(
    ui: &mut egui::Ui,
    section: ExplorerSection,
    root: &Path,
    index: &ProjectIndex,
    project_kind: crate::document::DocumentKind,
    tex_labels: Option<&crate::tex::labels::CompiledLabels>,
    query: &str,
) -> ExplorerProjectSectionOutcome {
    let mut outcome = ExplorerProjectSectionOutcome::default();
    let filtered = !query.is_empty();
    let mut shown = false;
    match section {
        ExplorerSection::Contents => {
            let mut ancestors: Vec<(usize, ExplorerBranchRow)> = Vec::new();
            let mut path = None;
            let indent_step = ui.spacing().indent;
            for entry in &index.outline {
                if path != Some(&entry.path) {
                    ancestors.clear();
                    path = Some(&entry.path);
                }
                while ancestors
                    .last()
                    .is_some_and(|(level, _)| *level >= entry.level)
                {
                    ancestors.pop();
                }
                if !outline_entry_matches_query(entry, query) {
                    continue;
                }
                shown = true;
                let indent =
                    explorer_branch_indent(ui.available_width(), indent_step, ancestors.len());
                let response =
                    explorer_index_row(ui, &entry.title, Some(&entry.line.to_string()), indent);
                let row = ExplorerBranchRow::new(response.rect, indent);
                if let Some((_, parent)) = ancestors.last_mut() {
                    parent.connect(ui, row);
                }
                ancestors.push((entry.level, row));
                outcome.focused |= response.has_focus();
                if response.clicked() {
                    outcome.target = Some((entry.path.clone(), entry.line));
                }
            }
        }
        ExplorerSection::Subfiles => {
            let paths = index
                .subfiles
                .iter()
                .filter(|path| explorer_path_matches_query(path, query));
            for path in paths {
                shown = true;
                let label = project_relative_path(root, path);
                let response = explorer_index_row(ui, &label, None, 0.0);
                #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                if ui.is_rect_visible(response.rect) {
                    crate::desktop_test::observe(&format!("explorer.subfile.{label}"), &response);
                }
                outcome.focused |= response.has_focus();
                if native_hover_text(response, path.display().to_string()).clicked() {
                    outcome.target = Some((path.clone(), 1));
                }
            }
        }
        ExplorerSection::Symbols => {
            let symbols = index
                .symbols
                .iter()
                .filter(|entry| symbol_entry_matches_query(entry, query));
            for symbol in symbols {
                shown = true;
                let kind = symbol.kind.label();
                let location = format!(
                    "{}:{} · {kind}",
                    project_relative_path(root, &symbol.path),
                    symbol.line
                );
                let response = explorer_index_row(ui, &symbol.name, Some(kind), 0.0);
                outcome.focused |= response.has_focus();
                if native_hover_text(response, location).clicked() {
                    outcome.target = Some((symbol.path.clone(), symbol.line));
                }
            }
        }
        ExplorerSection::Packages => {
            let tex = project_kind == crate::document::DocumentKind::Tex;
            let browse = crate::app::icons::action_button(
                ui,
                if tex {
                    "TeXdoc…"
                } else {
                    "Browse Typst packages…"
                },
            );
            outcome.focused |= browse.has_focus();
            if browse.clicked() {
                if tex {
                    outcome.tex_documentation = Some(String::new());
                } else {
                    outcome.open_package_manager = true;
                }
            }
            ui.separator();
            for package in index
                .packages
                .iter()
                .filter(|package| explorer_text_matches_query(package, query))
            {
                shown = true;
                let response = explorer_index_row(ui, package, None, 0.0);
                outcome.focused |= response.has_focus();
                if tex && response.clicked() {
                    outcome.tex_documentation = Some(package.clone());
                }
            }
        }
        ExplorerSection::Tags => {
            for tag in &index.tags {
                let number = tex_labels
                    .and_then(|labels| {
                        labels.displayed(&tag.label, tag.tex_kind, index.tex_mathtools)
                    })
                    .map(|label| label.number.as_str());
                if !reference_entry_matches_query(tag, query)
                    && !number.is_some_and(|number| explorer_text_matches_query(number, query))
                {
                    continue;
                }
                shown = true;
                let tag_uses = if project_kind == crate::document::DocumentKind::Tex {
                    index.reference_indexes_for_label(&tag.label)
                } else {
                    index.reference_indexes_for_tag(&tag.label)
                };
                let file = project_relative_path(root, &tag.path);
                let location = match number {
                    Some(number) => format!("{file}:{}\nAssigned number {number}", tag.line),
                    None => format!("{file}:{}", tag.line),
                };
                let expansion_id =
                    ui.make_persistent_id(("tag-references", &tag.path, tag.line, &tag.label));
                let mut expanded = ui
                    .ctx()
                    .data_mut(|data| data.get_persisted::<bool>(expansion_id))
                    .unwrap_or(false);
                let header = ui
                    .horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if !tag_uses.is_empty() {
                            let arrow = if expanded { "▾" } else { "▸" };
                            let disclosure = ui
                                .add_sized(
                                    [18.0, METRICS.explorer.row_height],
                                    egui::Button::new(arrow).frame(false),
                                )
                                .on_hover_text(if expanded {
                                    "Hide references"
                                } else {
                                    "Show references"
                                });
                            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                            if ui.is_rect_visible(disclosure.rect) {
                                crate::desktop_test::observe(
                                    &format!(
                                        "explorer.labels.disclosure.{}",
                                        crate::desktop_test::fingerprint(&tag.label)
                                    ),
                                    &disclosure,
                                );
                            }
                            outcome.focused |= disclosure.has_focus();
                            if disclosure.clicked() {
                                expanded = !expanded;
                                ui.ctx()
                                    .data_mut(|data| data.insert_persisted(expansion_id, expanded));
                            }
                        } else {
                            ui.add_space(18.0);
                        }
                        let line;
                        let detail = match number {
                            Some(number) => Some(number),
                            None if project_kind == crate::document::DocumentKind::Tex => None,
                            None => {
                                line = tag.line.to_string();
                                Some(line.as_str())
                            }
                        };
                        let response = explorer_index_row(ui, &tag.label, detail, 0.0);
                        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                        crate::desktop_test::observe(
                            &format!(
                                "explorer.labels.{}",
                                crate::desktop_test::fingerprint(&tag.label)
                            ),
                            &response,
                        );
                        outcome.focused |= response.has_focus();
                        let response = native_hover_text(response, location);
                        if response.clicked() {
                            outcome.target = Some((tag.path.clone(), tag.line));
                        }
                        response.rect
                    })
                    .inner;
                if expanded && !tag_uses.is_empty() {
                    let references = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.add_space(explorer_branch_indent(
                                ui.available_width(),
                                ui.spacing().indent,
                                2,
                            ));
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                for (position, reference_index) in tag_uses.iter().enumerate() {
                                    if position > 0 {
                                        ui.label(",");
                                    }
                                    let reference = &index.references[*reference_index];
                                    let tooltip = format!(
                                        "{}:{}",
                                        project_relative_path(root, &reference.path),
                                        reference.line
                                    );
                                    let button = ui
                                        .add(
                                            egui::Button::new(reference.line.to_string())
                                                .small()
                                                .frame(false),
                                        )
                                        .on_hover_text(tooltip);
                                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                                    if ui.is_rect_visible(button.rect) {
                                        crate::desktop_test::observe(
                                            &format!(
                                                "explorer.labels.reference.{}.{position}",
                                                crate::desktop_test::fingerprint(&tag.label)
                                            ),
                                            &button,
                                        );
                                    }
                                    outcome.focused |= button.has_focus();
                                    if button.clicked() {
                                        outcome.target =
                                            Some((reference.path.clone(), reference.line));
                                    }
                                }
                            })
                            .response
                            .rect
                        })
                        .inner;
                    let first_line = Rect::from_min_size(
                        references.min,
                        Vec2::new(
                            references.width(),
                            METRICS.explorer.row_height.min(references.height()),
                        ),
                    );
                    ExplorerBranchRow::new(header, 0.0)
                        .connect(ui, ExplorerBranchRow::new(first_line, 0.0));
                }
            }
        }
        ExplorerSection::References => {
            let exact = exact_reference_query(query);
            for reference in index.references.iter().filter(|entry| {
                exact.map_or_else(
                    || reference_entry_matches_query(entry, query),
                    |key| entry.label == key,
                )
            }) {
                shown = true;
                let location = format!(
                    "{}:{}",
                    project_relative_path(root, &reference.path),
                    reference.line
                );
                let response = explorer_index_row(
                    ui,
                    &reference.label,
                    Some(&reference.line.to_string()),
                    0.0,
                );
                outcome.focused |= response.has_focus();
                if native_hover_text(response, location).clicked() {
                    outcome.target = Some((reference.path.clone(), reference.line));
                }
            }
        }
        ExplorerSection::Files
        | ExplorerSection::Git
        | ExplorerSection::DrawSymbol
        | ExplorerSection::UndoHistory => {
            unreachable!("not a project index panel")
        }
    }
    if !shown {
        let empty = if filtered {
            "No matches"
        } else {
            match section {
                ExplorerSection::Contents => "No headings",
                ExplorerSection::Subfiles => "No included files",
                ExplorerSection::Symbols => "No definitions or functions",
                ExplorerSection::Packages => "No packages",
                ExplorerSection::Tags => "No labels",
                ExplorerSection::References => "No references",
                ExplorerSection::Files
                | ExplorerSection::Git
                | ExplorerSection::DrawSymbol
                | ExplorerSection::UndoHistory => {
                    unreachable!("not a project index panel")
                }
            }
        };
        ui.label(RichText::new(empty).size(theme::TYPE.supporting).weak());
    }
    outcome
}

pub(super) fn project_relative_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

fn explorer_branch_indent(width: f32, step: f32, depth: usize) -> f32 {
    (depth.min(METRICS.explorer.outline_max_depth) as f32 * step).min(width.max(0.0) * 0.4)
}

#[derive(Clone, Copy)]
struct ExplorerBranchRow {
    anchor: Pos2,
    next_branch_y: f32,
}

impl ExplorerBranchRow {
    fn new(rect: Rect, indent: f32) -> Self {
        Self {
            anchor: Pos2::new(rect.left() + theme::SPACE.small + indent, rect.center().y),
            next_branch_y: rect.bottom(),
        }
    }

    fn connect(&mut self, ui: &egui::Ui, child: Self) {
        let segments = self.segments(child, ui.spacing().icon_width * 0.5);
        let clip = ui.clip_rect();
        let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        for segment in segments {
            // The painter clips crossing segments. Avoid submitting guides
            // that cannot intersect the visible part of the panel.
            let bounds = Rect::from_two_pos(segment[0], segment[1]);
            if bounds.intersects(clip) {
                ui.painter().line_segment(segment, stroke);
            }
        }
        self.next_branch_y = child.anchor.y;
    }

    fn segments(&self, child: Self, guide_offset: f32) -> [[Pos2; 2]; 2] {
        let end = child.anchor - Vec2::new(theme::SPACE.tight, 0.0);
        let x = (self.anchor.x + guide_offset).min(end.x - theme::SPACE.tight);
        let elbow = Pos2::new(x, end.y);
        [
            [Pos2::new(x, self.next_branch_y.min(end.y)), elbow],
            [elbow, end],
        ]
    }
}

pub(super) fn explorer_index_row(
    ui: &mut egui::Ui,
    label: &str,
    detail: Option<&str>,
    indent: f32,
) -> egui::Response {
    let size = Vec2::new(ui.available_width().max(1.0), METRICS.explorer.row_height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    let visuals = ui.style().interact(&response);
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, theme::RADIUS.row as f32, visuals.weak_bg_fill);
    }

    let painter = ui.painter().with_clip_rect(rect);
    let font = theme::supporting_font();
    let left = (rect.left() + theme::SPACE.small + indent).min(rect.right());
    let scroll = ui.spacing().scroll;
    let floating_scrollbar = if scroll.floating {
        (scroll.bar_width + scroll.bar_outer_margin - scroll.allocated_width()).max(0.0)
    } else {
        0.0
    };
    let right = (rect.right() - theme::SPACE.small - floating_scrollbar).max(left);
    let show_detail = detail.is_some() && right - left >= METRICS.explorer.detail_breakpoint;
    let detail_width = if show_detail {
        painter
            .layout_no_wrap(
                detail.unwrap_or_default().into(),
                font.clone(),
                ui.visuals().weak_text_color(),
            )
            .size()
            .x
            + theme::SPACE.small
    } else {
        0.0
    };
    let show_detail = show_detail && detail_width <= (right - left) * 0.45;
    let label_clip = Rect::from_min_max(
        Pos2::new(left, rect.top()),
        Pos2::new(
            if show_detail {
                right - detail_width
            } else {
                right
            },
            rect.bottom(),
        ),
    );
    painter.with_clip_rect(label_clip).text(
        Pos2::new(left, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font.clone(),
        ui.visuals().text_color(),
    );
    if show_detail {
        painter.text(
            Pos2::new(right, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            detail.unwrap_or_default(),
            font,
            ui.visuals().weak_text_color(),
        );
    }
    response
}

fn paint_tree_disclosure(
    ui: &mut egui::Ui,
    node: &WorkspaceNode,
    state: egui_ltreeview::CloserState,
) {
    let (small, _) = ui.spacing().icon_rectangles(ui.max_rect());
    let visuals = if state.is_hovered {
        ui.visuals().widgets.hovered
    } else {
        ui.visuals().widgets.inactive
    };
    let rect =
        Rect::from_center_size(small.center(), small.size() * 0.75).expand(visuals.expansion);
    let openness = ui.ctx().animate_bool(
        egui::Id::new((ui.ctx().viewport_id(), "workspace-disclosure", &node.path)),
        state.is_open,
    );
    let rotation = egui::emath::Rot2::from_angle((openness - 1.0) * std::f32::consts::FRAC_PI_2);
    let mut points = vec![rect.left_top(), rect.right_top(), rect.center_bottom()];
    for point in &mut points {
        *point = rect.center() + rotation * (*point - rect.center());
    }
    // Borderless selection deliberately has no stroke. The tree copies that
    // stroke into its row foreground, so read the untouched theme as icons do.
    let style = ui.ctx().style_of(ui.ctx().theme());
    let color = if state.is_hovered {
        style.visuals.widgets.hovered.fg_stroke.color
    } else {
        style.visuals.text_color()
    };
    ui.painter()
        .add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    {
        let response = ui.interact(
            ui.max_rect(),
            ui.id().with(("disclosure-observation", &node.path)),
            Sense::hover(),
        );
        crate::desktop_test::observe(
            &format!("explorer.disclosure.{}", node.relative_path.display()),
            &response,
        );
    }
}

pub(super) fn paint_tree_icon(ui: &mut egui::Ui, folder: bool) {
    let rect = ui.available_rect_before_wrap().shrink(theme::SPACE.tight);
    let size = METRICS.explorer.tree_icon_size.min(rect.size());
    let rect = Rect::from_center_size(rect.center(), size);
    // The tree derives its selected foreground from selection.stroke, which
    // is transparent for our borderless rows. Read the theme foreground instead.
    let color = ui.ctx().style_of(ui.ctx().theme()).visuals.text_color();
    paint_ui_icon(
        ui.painter(),
        rect,
        if folder { UiIcon::Folder } else { UiIcon::File },
        color,
    );
}

fn paint_filetype_icon(ui: &mut egui::Ui, path: &Path) {
    let rect = ui.available_rect_before_wrap().shrink(theme::SPACE.tight);
    let size = METRICS.explorer.tree_icon_size.min(rect.size());
    let rect = Rect::from_center_size(rect.center(), size);
    let color = ui.ctx().style_of(ui.ctx().theme()).visuals.text_color();
    if !crate::file_icons::paint(
        ui.painter(),
        rect,
        crate::file_icons::for_path(Some(path)),
        color,
    ) {
        paint_ui_icon(ui.painter(), rect, UiIcon::File, color);
    }
}

#[cfg(test)]
mod read_only_tests {
    use super::{Input, show};
    use crate::{
        app::FileDropTarget,
        explorer::{ExplorerOrder, ExplorerPanelState, ExplorerSection},
        project_index::ProjectIndex,
        workspace::{WorkspaceNode, WorkspaceSnapshot},
    };
    use eframe::egui::{Pos2, Vec2};
    use egui_kittest::{Harness, kittest::Queryable as _};
    use std::{
        path::{Path, PathBuf},
        sync::Arc,
    };

    #[derive(Default)]
    struct State {
        panel: ExplorerPanelState,
        drawing: crate::handwriting::Drawing,
        read_only: bool,
        offered_drop: bool,
        opened: Option<PathBuf>,
        context_menu: Option<PathBuf>,
        change_root: bool,
    }

    fn harness(read_only: bool) -> Harness<'static, State> {
        let root = PathBuf::from("/overleaf/project");
        let file = |name: &str| WorkspaceNode {
            name: name.into(),
            path: root.join(name),
            relative_path: name.into(),
            kind: crate::workspace::WorkspaceNodeKind::File,
            children: Vec::new(),
        };
        let snapshot = Arc::new(WorkspaceSnapshot {
            root: root.clone(),
            nodes: vec![
                WorkspaceNode {
                    name: "chapters".into(),
                    path: root.join("chapters"),
                    relative_path: "chapters".into(),
                    kind: crate::workspace::WorkspaceNodeKind::Directory,
                    children: vec![file("chapters/section.tex")],
                },
                file("main.tex"),
                file("notes.tex"),
            ],
        });
        let index = ProjectIndex::default();
        let statuses = crate::git::editor::FileStatuses::default();
        Harness::builder()
            .with_size(Vec2::new(400.0, 800.0))
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(
                move |ui, state: &mut State| {
                    let drop_id = super::super::viewport_scoped_id(ui.ctx(), "file-drop-target");
                    ui.ctx()
                        .data_mut(|data| data.remove::<FileDropTarget>(drop_id));
                    let output = show(
                        ui,
                        Input {
                            root: &root,
                            label: "Overleaf project",
                            status: state.read_only.then_some(super::WorkspaceStatus {
                                text: "Ready",
                                tone: super::WorkspaceStatusTone::Ready,
                            }),
                            snapshot: Some(&snapshot),
                            index: &index,
                            tex_labels: None,
                            history: None,
                            project_kind: crate::document::DocumentKind::Tex,
                            active: None,
                            preview: None,
                            statuses: &statuses,
                            error: None,
                            order: ExplorerOrder::default(),
                            git_visible: false,
                            read_only: state.read_only,
                            tex: true,
                            handwriting: Default::default(),
                        },
                        &mut state.panel,
                        &mut state.drawing,
                        |_| Default::default(),
                    );
                    state.offered_drop = ui
                        .ctx()
                        .data(|data| data.get_temp::<FileDropTarget>(drop_id).is_some());
                    if let Some(path) = output.open {
                        state.opened = Some(path);
                    }
                    if let Some(menu) = output.context_menu {
                        state.context_menu = Some(menu.path);
                    }
                    state.change_root |= output.change_root;
                },
                State {
                    read_only,
                    ..Default::default()
                },
            )
    }

    #[test]
    fn read_only_explorer_offers_no_folder_file_or_panel_import_targets() {
        for read_only in [false, true] {
            let mut harness = harness(read_only);
            harness.run();
            for label in ["chapters", "main.tex"] {
                let row = harness.get_by_label(label).rect();
                harness.hover_at(row.center());
                harness.run();
                assert_eq!(harness.state().offered_drop, !read_only, "{label}");
            }
            harness.hover_at(Pos2::new(350.0, 750.0));
            harness.run();
            assert_eq!(harness.state().offered_drop, !read_only);
        }
    }

    #[test]
    fn managed_explorer_keeps_context_menus_open_and_search_without_local_imports() {
        for read_only in [false, true] {
            let mut harness = harness(read_only);
            harness.run();
            harness.get_by_label("main.tex").click_secondary();
            harness.run();
            assert!(harness.state().context_menu.is_some());
        }
        let mut harness = harness(true);
        harness.run();
        harness.get_by_label("main.tex").click();
        harness.step();
        harness.get_by_label("main.tex").click();
        harness.step();
        assert_eq!(
            harness.state().opened.as_deref(),
            Some(Path::new("/overleaf/project/main.tex"))
        );
        harness.state_mut().panel.focus_search();
        harness.run();
        harness.get_by_label("Find in Files").type_text("main");
        harness.run();
        assert_eq!(harness.state().panel.query(ExplorerSection::Files), "main");
        harness.get_by_label("main.tex");
        assert!(harness.query_by_label("notes.tex").is_none());
    }

    #[test]
    fn read_only_workspace_header_still_requests_connection_management() {
        let mut harness = harness(true);
        harness.run();
        harness.get_by_label("Overleaf project").click();
        harness.step();
        harness.get_by_label("Overleaf project").click();
        harness.step();
        assert!(harness.state().change_root);
    }
}

#[cfg(test)]
mod disclosure_tests {
    use super::add_workspace_nodes;
    use crate::{theme, workspace::WorkspaceNode};
    use eframe::egui::{self, Pos2, Vec2};
    use egui_kittest::{Harness, kittest::Queryable as _};
    use egui_ltreeview::{TreeView, TreeViewState};
    use std::path::PathBuf;

    #[test]
    fn selected_focused_folder_keeps_visible_disclosure_after_pointer_leaves() {
        for appearance in [egui::Theme::Light, egui::Theme::Dark] {
            let root = PathBuf::from("/workspace");
            let folder = root.join("chapters");
            let nodes = vec![WorkspaceNode {
                name: "chapters".into(),
                path: folder.clone(),
                relative_path: "chapters".into(),
                kind: crate::workspace::WorkspaceNodeKind::Directory,
                children: Vec::new(),
            }];
            let mut state = TreeViewState::default();
            state.set_one_selected(folder.clone());
            state.set_openness(folder, false);
            let mut harness = Harness::builder()
                .with_size(Vec2::new(400.0, 200.0))
                .build_ui_state(
                    move |ui, state: &mut TreeViewState<PathBuf>| {
                        ui.ctx().set_theme(appearance);
                        theme::apply_active_row_selection(ui);
                        let id = egui::Id::new("selected-folder-disclosure");
                        ui.memory_mut(|memory| memory.request_focus(id));
                        let context = ui.ctx().clone();
                        TreeView::new(id).allow_drag_and_drop(false).show_state(
                            ui,
                            state,
                            |builder| {
                                add_workspace_nodes(
                                    builder,
                                    &nodes,
                                    None,
                                    None,
                                    &context,
                                    None,
                                    &crate::git::editor::FileStatuses::default(),
                                );
                            },
                        );
                    },
                    state,
                );
            harness.run();
            harness.get_by_label("chapters");
            harness.hover_at(Pos2::new(350.0, 150.0));
            harness.run();
            assert!(
                harness.output().shapes.iter().any(|clipped| {
                    matches!(&clipped.shape, egui::Shape::Path(path)
                    if path.points.len() == 3 && path.fill.a() > 0)
                }),
                "selected folder disclosure disappeared in {appearance:?}"
            );
        }
    }
}

#[cfg(test)]
mod workspace_handoff_tests {
    use super::{Input, show};
    use crate::{
        explorer::{ExplorerOrder, ExplorerPanelState},
        project_index::ProjectIndex,
        workspace::{WorkspaceNode, WorkspaceNodeKind, WorkspaceSnapshot},
    };
    use eframe::egui::{self, Vec2};
    use egui_kittest::{Harness, kittest::Queryable as _};
    use std::{path::PathBuf, sync::Arc};

    struct State {
        panel: ExplorerPanelState,
        drawing: crate::handwriting::Drawing,
        snapshot: Arc<WorkspaceSnapshot>,
        remote: bool,
    }

    fn snapshot(root: &str, count: usize) -> Arc<WorkspaceSnapshot> {
        let root = PathBuf::from(root);
        let nodes = (0..count)
            .map(|index| {
                let name = if count == 1 {
                    "main.tex".to_owned()
                } else {
                    format!("file-{index:03}-{}.tex", "long-name-".repeat(30))
                };
                WorkspaceNode {
                    name: name.clone().into(),
                    path: root.join(&name),
                    relative_path: name.into(),
                    kind: WorkspaceNodeKind::File,
                    children: vec![],
                }
            })
            .collect();
        Arc::new(WorkspaceSnapshot { root, nodes })
    }

    fn harness() -> Harness<'static, State> {
        let index = ProjectIndex::default();
        let statuses = crate::git::editor::FileStatuses::default();
        let mut ready = false;
        Harness::builder()
            .with_size(Vec2::new(400.0, 700.0))
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(
                move |ui, state: &mut State| {
                    if !ready {
                        crate::theme::configure_test_fonts(ui.ctx());
                        ready = true;
                        return;
                    }
                    show(
                        ui,
                        Input {
                            root: &state.snapshot.root,
                            label: if state.remote {
                                "Overleaf project"
                            } else {
                                "Local project"
                            },
                            status: state.remote.then_some(super::WorkspaceStatus {
                                text: "Ready",
                                tone: super::WorkspaceStatusTone::Ready,
                            }),
                            snapshot: Some(&state.snapshot),
                            index: &index,
                            tex_labels: None,
                            history: None,
                            project_kind: crate::document::DocumentKind::Tex,
                            active: state.remote.then(|| state.snapshot.nodes[0].path.as_path()),
                            preview: None,
                            statuses: &statuses,
                            error: None,
                            order: ExplorerOrder::default(),
                            git_visible: false,
                            read_only: state.remote,
                            tex: true,
                            handwriting: Default::default(),
                        },
                        &mut state.panel,
                        &mut state.drawing,
                        |_| Default::default(),
                    );
                },
                State {
                    panel: Default::default(),
                    drawing: Default::default(),
                    snapshot: snapshot("/local/workspace", 200),
                    remote: false,
                },
            )
    }

    #[test]
    fn overleaf_workspace_handoff_reveals_small_tree_after_local_scrolling() {
        let mut harness = harness();
        harness.run();
        let first = harness.state().snapshot.nodes[0]
            .display_name()
            .into_owned();
        harness.hover_at(egui::pos2(150.0, 150.0));
        harness.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(-400.0, -900.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        });
        // Advance the fixed test clock through the wheel's kinetic tail.
        harness.run_steps(120);
        assert!(
            harness.query_by_label(&first).is_none(),
            "old tree must actually scroll"
        );
        let (scrolled_label, scrolled_rect) = harness
            .state()
            .snapshot
            .nodes
            .iter()
            .find_map(|node| {
                let label = node.display_name().into_owned();
                let rect = harness.query_by_label(&label).map(|row| row.rect())?;
                Some((label, rect))
            })
            .expect("some rows remain visible in the scrolled local workspace");
        harness.state_mut().snapshot = snapshot("/local/workspace", 200);
        harness.run_steps(3);
        assert_eq!(
            harness.get_by_label(&scrolled_label).rect(),
            scrolled_rect,
            "a new snapshot for the same root must preserve scrolling"
        );
        assert!(harness.query_by_label(&first).is_none());
        harness.state_mut().snapshot = snapshot("/overleaf/project", 1);
        harness.state_mut().remote = true;
        harness.run_steps(3);
        harness.get_by_label("main.tex");
        harness.run_steps(5);
        harness.get_by_label("main.tex");
        harness.state_mut().snapshot = snapshot("/local/workspace", 200);
        harness.state_mut().remote = false;
        harness.run_steps(3);
        assert_eq!(
            harness.get_by_label(&scrolled_label).rect(),
            scrolled_rect,
            "returning to a workspace restores its own scroll position"
        );
    }

    #[test]
    fn tiny_file_list_cannot_scroll_its_only_file_into_empty_space() {
        let mut harness = harness();
        harness.state_mut().snapshot = snapshot("/overleaf/project", 1);
        harness.state_mut().remote = true;
        harness.run();
        let initial_rect = harness.get_by_label("main.tex").rect();
        harness.hover_at(egui::pos2(150.0, 150.0));
        harness.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -10_000.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        });
        // Advance the fixed test clock through the wheel's kinetic tail.
        harness.run_steps(120);
        assert_eq!(
            harness.get_by_label("main.tex").rect(),
            initial_rect,
            "the single file must not scroll above its initial hidden-search position"
        );
        harness.run_steps(12);
        assert_eq!(harness.get_by_label("main.tex").rect(), initial_rect);
    }
}

#[cfg(test)]
#[path = "explorer_header_tests.rs"]
mod header_tests;

#[cfg(test)]
mod branch_tests {
    use super::{explorer_branch_indent, explorer_index_row, show_project_index_section};
    use crate::{
        document::DocumentKind,
        explorer::ExplorerSection,
        project_index::{OutlineEntry, ProjectIndex},
    };
    use eframe::egui::{self, Color32, Rect, Stroke, Vec2};
    use egui_kittest::{Harness, kittest::Queryable as _};
    use std::path::Path;

    #[test]
    fn explorer_contents_guides_connect_siblings_and_keep_another_file_separate() {
        let root = Path::new("/workspace");
        let index = ProjectIndex {
            outline: [
                ("Parent", "first.tex", 1),
                ("One", "first.tex", 3),
                ("Two", "first.tex", 3),
                ("Other file", "second.tex", 4),
            ]
            .into_iter()
            .enumerate()
            .map(|(line, (title, file, level))| OutlineEntry {
                title: title.into(),
                path: root.join(file),
                line: line + 1,
                level,
            })
            .collect(),
            ..Default::default()
        };
        let guide = Stroke::new(1.0, Color32::MAGENTA);
        let primary = Color32::from_rgb(18, 38, 44);
        let mut harness = Harness::builder()
            .with_size(Vec2::new(280.0, 240.0))
            .build_ui_state(
                |ui, destination| {
                    let visuals = ui.visuals_mut();
                    visuals.override_text_color = Some(primary);
                    visuals.widgets.noninteractive.bg_stroke = guide;
                    let outcome = show_project_index_section(
                        ui,
                        ExplorerSection::Contents,
                        root,
                        &index,
                        DocumentKind::Tex,
                        None,
                        "",
                    );
                    if outcome.target.is_some() {
                        *destination = outcome.target;
                    }
                },
                None,
            );
        harness.run();
        let segments: Vec<_> = harness
            .output()
            .shapes
            .iter()
            .filter_map(|shape| match shape.shape {
                egui::Shape::LineSegment { points, stroke } if stroke == guide => Some(points),
                _ => None,
            })
            .collect();
        let [trunk, one, extension, two] = segments.as_slice() else {
            panic!("two heading hooks must share a trunk: {segments:?}");
        };
        assert_eq!(trunk[1], extension[0]);
        assert_eq!(trunk[1], one[0]);
        assert_eq!(extension[1], two[0]);
        assert!(one[1].x > one[0].x && two[1].x > two[0].x);
        assert!(harness.output().shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.job.text == "Parent"
                && text.galley.job.sections[0].format.color == primary
        )));
        harness.get_by_label("Two").click();
        harness.run();
        assert_eq!(*harness.state(), Some((root.join("first.tex"), 3)));
    }

    #[test]
    fn explorer_branch_indent_preserves_text_room_in_a_deep_narrow_tree() {
        assert_eq!(explorer_branch_indent(40.0, 16.0, 100), 16.0);
        let mut harness = Harness::builder()
            .with_size(Vec2::new(88.0, 60.0))
            .build_ui(|ui| {
                explorer_index_row(
                    ui,
                    "Long important heading",
                    Some("1234567890"),
                    explorer_branch_indent(ui.available_width(), 16.0, 100),
                );
            });
        harness.run();
        let heading = harness
            .output()
            .shapes
            .iter()
            .find(|shape| {
                matches!(&shape.shape,
                    egui::Shape::Text(text) if text.galley.job.text == "Long important heading"
                )
            })
            .expect("primary label still paints in a narrow tree");
        assert!(heading.clip_rect.width() > 12.0);
        assert!(
            !harness
                .output()
                .shapes
                .iter()
                .any(|shape| matches!(&shape.shape,
                    egui::Shape::Text(text) if text.galley.job.text == "1234567890"
                ))
        );
    }

    #[test]
    fn explorer_index_details_fit_before_a_floating_scrollbar() {
        let mut harness = Harness::builder()
            .with_size(Vec2::new(240.0, 100.0))
            .build_ui_state(
                |ui, row: &mut Rect| {
                    ui.spacing_mut().scroll = egui::style::ScrollStyle::floating();
                    *row = explorer_index_row(ui, "Heading", Some("42"), 0.0).rect;
                },
                Rect::NOTHING,
            );
        harness.run();
        let detail = harness
            .output()
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == "42" => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .expect("wide row shows its detail");
        let scrollbar_left =
            harness.state().right() - egui::style::ScrollStyle::floating().bar_width;
        assert!(detail.right() <= scrollbar_left);
    }
}

#[cfg(test)]
mod label_tests {
    use super::{ExplorerSection, show_project_index_section};
    use crate::{
        document::DocumentKind,
        project_index::{ProjectIndex, ReferenceEntry},
        tex::labels::{AuxRecord, CompiledLabels, Kind, aux_record},
    };
    use eframe::egui::Vec2;
    use egui_kittest::{Harness, kittest::Queryable as _};
    use std::path::Path;

    #[test]
    fn labels_panel_find_matches_compiler_number_and_navigates_to_the_source_line() {
        let root = Path::new("/workspace");
        let path = root.join("main.tex");
        let index = ProjectIndex {
            tags: vec![ReferenceEntry {
                path: path.clone(),
                line: 19,
                label: "thm:result".into(),
                tex_kind: None,
            }],
            ..Default::default()
        };
        let mut labels = CompiledLabels::default();
        let Some(AuxRecord::Label(key, label)) = aux_record(r"\newlabel{thm:result}{{3.12}{1}}")
        else {
            panic!("fixture should be a label");
        };
        labels.record(key, label);
        let mut harness = Harness::builder()
            .with_size(Vec2::new(300.0, 200.0))
            .build_ui_state(
                |ui, destination| {
                    let outcome = show_project_index_section(
                        ui,
                        ExplorerSection::Tags,
                        root,
                        &index,
                        DocumentKind::Tex,
                        Some(&labels),
                        "3.12",
                    );
                    if outcome.target.is_some() {
                        *destination = outcome.target;
                    }
                },
                None,
            );
        harness.run();
        harness.get_by_label("thm:result").click();
        harness.run();
        assert_eq!(*harness.state(), Some((path, 19)));
    }

    #[test]
    fn labels_panel_number_search_skips_mathtools_hidden_equations() {
        let root = Path::new("/workspace");
        let mut index = ProjectIndex {
            tags: ["eq:referenced", "eq:hidden"]
                .into_iter()
                .enumerate()
                .map(|(line, key)| ReferenceEntry {
                    path: root.join("main.tex"),
                    line: line + 1,
                    label: key.into(),
                    tex_kind: Some(Kind::Equation),
                })
                .collect(),
            ..Default::default()
        };
        index.tex_mathtools.observe("showonlyrefs");
        let mut labels = CompiledLabels::default();
        for key in ["eq:referenced", "eq:hidden"] {
            let record = format!(r"\newlabel{{{key}}}{{{{2.1}}{{1}}{{}}{{equation.2.1}}{{}}}}");
            let Some(AuxRecord::Label(key, label)) = aux_record(&record) else {
                panic!("fixture should be a label");
            };
            labels.record(key, label);
        }
        labels.record_mathtools_reference("eq:referenced");
        let mut harness = Harness::builder().build_ui(|ui| {
            show_project_index_section(
                ui,
                ExplorerSection::Tags,
                root,
                &index,
                DocumentKind::Tex,
                Some(&labels),
                "2.1",
            );
        });
        harness.run();
        assert!(harness.query_by_label("eq:referenced").is_some());
        assert!(harness.query_by_label("eq:hidden").is_none());
    }
}
