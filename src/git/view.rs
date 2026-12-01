//! Read-only Git presentation. Rendering emits typed actions and has no access
//! to repository handles, workers, or the filesystem.
use super::DiffView;
use crate::{
    git::repository::{
        DiffKind, DiffSelection, Entry, Operation, Snapshot,
        diff::{LineChangeCounts, parse_hunks},
    },
    settings::GitDiffStyle,
    theme,
};
use eframe::egui;
use std::{ops::Range, path::PathBuf, sync::Arc};

pub(super) struct Input<'a> {
    pub(super) toolbar_style: crate::settings::ToolbarStyle,
    pub(super) snapshot: &'a Snapshot,
    pub(super) message: &'a str,
    pub(super) commit_message: &'a str,
    pub(super) failed: bool,
    pub(super) diff: Option<&'a DiffView>,
    pub(super) diff_style: GitDiffStyle,
    pub(super) busy: bool,
    pub(super) dirty: bool,
    pub(super) local_copy_pending: bool,
}

#[derive(Default)]
pub(crate) struct Output {
    pub(crate) setup: bool,
    pub(super) operation: Option<Operation>,
    pub(super) commit_message: Option<String>,
    pub(super) revealed: Option<DiffSelection>,
    pub(crate) open_file_diff: Option<PathBuf>,
    #[cfg(test)]
    pub(super) rendered_change_rows: usize,
}

#[derive(Default)]
pub(super) struct Cache {
    commit_message: String,
    diff_layout: Option<DiffLayout>,
    diff_model: Option<DiffModel>,
    diff_counts: Option<DiffCounts>,
}

#[derive(Debug)]
struct DiffLayout {
    content: Arc<str>,
    style: DiffStyle,
    max_width: f32,
    font_cache: Arc<egui::Galley>,
    galley: Arc<egui::Galley>,
}

#[derive(Debug, PartialEq)]
struct DiffStyle {
    font: egui::FontId,
    colors: [egui::Color32; 4],
    backgrounds: [egui::Color32; 4],
    changed_backgrounds: [egui::Color32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiffLineKind {
    Added,
    Removed,
    Hunk,
    Context,
    Meta,
}

#[derive(Debug, Clone)]
struct DiffCell {
    text: String,
    kind: DiffLineKind,
    line: Option<usize>,
    changed: Option<Range<usize>>,
    source_row: Option<usize>,
}

#[derive(Debug, Clone)]
struct DiffRow {
    full: Option<DiffCell>,
    left: Option<DiffCell>,
    right: Option<DiffCell>,
}

#[derive(Debug)]
struct DiffModel {
    content: Arc<str>,
    rows: Vec<DiffRow>,
}

#[derive(Debug)]
struct DiffCounts {
    content: Arc<str>,
    counts: LineChangeCounts,
}

impl DiffStyle {
    fn from_ui(ui: &egui::Ui) -> Self {
        let palette = theme::palette(ui.ctx());
        Self {
            font: egui::TextStyle::Monospace.resolve(ui.style()),
            colors: [
                palette.success,
                palette.error,
                palette.info,
                ui.visuals().text_color(),
            ],
            backgrounds: [
                palette.success.gamma_multiply(0.16),
                palette.error.gamma_multiply(0.16),
                palette.info.gamma_multiply(0.14),
                egui::Color32::TRANSPARENT,
            ],
            changed_backgrounds: [
                palette.success.gamma_multiply(0.40),
                palette.error.gamma_multiply(0.40),
                palette.info.gamma_multiply(0.26),
                egui::Color32::TRANSPARENT,
            ],
        }
    }

    fn color(&self, kind: DiffLineKind) -> egui::Color32 {
        self.colors[match kind {
            DiffLineKind::Added => 0,
            DiffLineKind::Removed => 1,
            DiffLineKind::Hunk => 2,
            DiffLineKind::Context | DiffLineKind::Meta => 3,
        }]
    }

    fn background(&self, kind: DiffLineKind) -> egui::Color32 {
        self.backgrounds[match kind {
            DiffLineKind::Added => 0,
            DiffLineKind::Removed => 1,
            DiffLineKind::Hunk => 2,
            DiffLineKind::Context | DiffLineKind::Meta => 3,
        }]
    }

    fn changed_background(&self, kind: DiffLineKind) -> egui::Color32 {
        self.changed_backgrounds[match kind {
            DiffLineKind::Added => 0,
            DiffLineKind::Removed => 1,
            DiffLineKind::Hunk => 2,
            DiffLineKind::Context | DiffLineKind::Meta => 3,
        }]
    }

    fn layout_job(&self, content: &str) -> egui::text::LayoutJob {
        let mut layout = egui::text::LayoutJob::default();
        for line in content.split_inclusive('\n') {
            let kind = diff_line_kind(line);
            layout.append(
                line,
                0.0,
                egui::TextFormat {
                    font_id: self.font.clone(),
                    color: self.color(kind),
                    background: self.background(kind),
                    ..Default::default()
                },
            );
        }
        layout
    }
}

impl Cache {
    pub(super) fn diff_galley(
        &mut self,
        ui: &egui::Ui,
        content: &Arc<str>,
        max_width: f32,
    ) -> Arc<egui::Galley> {
        let style = DiffStyle::from_ui(ui);
        // As with viewport_fonts, an empty layout witnesses egui's font-cache
        // lifetime. Fonts, density, and atlas resets must invalidate retained
        // galleys even if the logical FontId stayed the same.
        let font_cache = ui.fonts_mut(|fonts| {
            fonts.layout_no_wrap(String::new(), egui::FontId::default(), egui::Color32::WHITE)
        });
        if let Some(layout) = &self.diff_layout
            && Arc::ptr_eq(&layout.content, content)
            && layout.style == style
            && layout.max_width == max_width
            && Arc::ptr_eq(&layout.font_cache, &font_cache)
        {
            return Arc::clone(&layout.galley);
        }
        let mut job = style.layout_job(content);
        job.wrap.max_width = max_width;
        job.wrap.break_anywhere = true;
        let galley = ui.painter().layout_job(job);
        self.diff_layout = Some(DiffLayout {
            content: Arc::clone(content),
            style,
            max_width,
            font_cache,
            galley: Arc::clone(&galley),
        });
        galley
    }

    fn diff_model(&mut self, content: &Arc<str>) -> &DiffModel {
        let replace = self
            .diff_model
            .as_ref()
            .is_none_or(|model| !Arc::ptr_eq(&model.content, content));
        if replace {
            let rows = side_by_side_rows(content);
            self.diff_model = Some(DiffModel {
                content: Arc::clone(content),
                rows,
            });
        }
        self.diff_model
            .as_ref()
            .expect("diff model was inserted above")
    }

    fn diff_counts(&mut self, content: &Arc<str>) -> LineChangeCounts {
        let replace = self
            .diff_counts
            .as_ref()
            .is_none_or(|cached| !Arc::ptr_eq(&cached.content, content));
        if replace {
            let counts = parse_hunks(content)
                .map(|hunks| LineChangeCounts::from_hunks(&hunks))
                .unwrap_or_default();
            self.diff_counts = Some(DiffCounts {
                content: Arc::clone(content),
                counts,
            });
        }
        self.diff_counts
            .as_ref()
            .expect("diff counts were inserted above")
            .counts
    }
}

fn diff_line_kind(line: &str) -> DiffLineKind {
    if line.starts_with("@@") {
        DiffLineKind::Hunk
    } else if line.starts_with('+') {
        DiffLineKind::Added
    } else if line.starts_with('-') {
        DiffLineKind::Removed
    } else {
        DiffLineKind::Context
    }
}

fn line_body(line: &str) -> &str {
    line.strip_suffix('\n')
        .unwrap_or(line)
        .strip_suffix('\r')
        .unwrap_or_else(|| line.strip_suffix('\n').unwrap_or(line))
}

fn diff_cell(line: &str, kind: DiffLineKind, strip_prefix: bool) -> DiffCell {
    let text = if strip_prefix {
        line.get(1..).unwrap_or_default()
    } else {
        line
    };
    DiffCell {
        text: line_body(text).to_owned(),
        kind,
        line: None,
        changed: None,
        source_row: None,
    }
}

fn side_by_side_rows(content: &str) -> Vec<DiffRow> {
    let mut rows = Vec::new();
    let mut in_hunk = false;
    let mut old_line = 0;
    let mut new_line = 0;
    let mut source_row = 0;
    let mut removed = Vec::<DiffCell>::new();
    let mut added = Vec::<DiffCell>::new();

    let flush_changes =
        |rows: &mut Vec<DiffRow>, removed: &mut Vec<DiffCell>, added: &mut Vec<DiffCell>| {
            let count = removed.len().max(added.len());
            for index in 0..count {
                let mut left = removed.get(index).cloned();
                let mut right = added.get(index).cloned();
                match (&mut left, &mut right) {
                    (Some(left), Some(right)) => {
                        let (left_changed, right_changed) =
                            intra_line_change_ranges(&left.text, &right.text);
                        left.changed = left_changed;
                        right.changed = right_changed;
                    }
                    (Some(left), None) | (None, Some(left)) => {
                        if !left.text.is_empty() {
                            left.changed = Some(0..left.text.len());
                        }
                    }
                    (None, None) => {}
                }
                rows.push(DiffRow {
                    full: None,
                    left,
                    right,
                });
            }
            removed.clear();
            added.clear();
        };

    for raw in content.split_inclusive('\n') {
        let line = line_body(raw);
        if line.starts_with("@@") {
            flush_changes(&mut rows, &mut removed, &mut added);
            rows.push(DiffRow {
                full: Some(diff_cell(line, DiffLineKind::Hunk, false)),
                left: None,
                right: None,
            });
            if let Some((old_start, new_start)) = hunk_line_starts(line) {
                old_line = old_start;
                new_line = new_start;
            }
            in_hunk = true;
            continue;
        }
        if !in_hunk {
            rows.push(DiffRow {
                full: Some(diff_cell(line, DiffLineKind::Meta, false)),
                left: None,
                right: None,
            });
            continue;
        }
        let current_kind = line.as_bytes().first().copied();
        match current_kind {
            Some(b'-') => {
                removed.push(DiffCell {
                    text: line.get(1..).unwrap_or_default().to_owned(),
                    kind: DiffLineKind::Removed,
                    line: Some(old_line),
                    changed: None,
                    source_row: Some(source_row),
                });
                old_line = old_line.saturating_add(1);
            }
            Some(b'+') => {
                added.push(DiffCell {
                    text: line.get(1..).unwrap_or_default().to_owned(),
                    kind: DiffLineKind::Added,
                    line: Some(new_line),
                    changed: None,
                    source_row: Some(source_row),
                });
                new_line = new_line.saturating_add(1);
            }
            Some(b' ') => {
                flush_changes(&mut rows, &mut removed, &mut added);
                let context = line.get(1..).unwrap_or_default().to_owned();
                let cell = DiffCell {
                    text: context,
                    kind: DiffLineKind::Context,
                    line: Some(old_line),
                    changed: None,
                    source_row: Some(source_row),
                };
                old_line = old_line.saturating_add(1);
                let right = DiffCell {
                    line: Some(new_line),
                    ..cell.clone()
                };
                new_line = new_line.saturating_add(1);
                rows.push(DiffRow {
                    full: None,
                    left: Some(cell.clone()),
                    right: Some(right),
                });
            }
            Some(b'\\') => {
                flush_changes(&mut rows, &mut removed, &mut added);
                rows.push(DiffRow {
                    full: Some(diff_cell(line, DiffLineKind::Meta, false)),
                    left: None,
                    right: None,
                });
            }
            _ => {
                flush_changes(&mut rows, &mut removed, &mut added);
                rows.push(DiffRow {
                    full: Some(diff_cell(line, DiffLineKind::Meta, false)),
                    left: None,
                    right: None,
                });
            }
        }
        if matches!(current_kind, Some(b' ' | b'+' | b'-')) {
            source_row += 1;
        }
    }
    flush_changes(&mut rows, &mut removed, &mut added);
    rows
}

pub(crate) fn hunk_line_starts(line: &str) -> Option<(usize, usize)> {
    let mut fields = line.split_whitespace();
    fields.next()?;
    let old = fields.next()?.strip_prefix('-')?;
    let new = fields.next()?.strip_prefix('+')?;
    let start = |range: &str| {
        range
            .split_once(',')
            .map_or(range, |(start, _)| start)
            .parse::<usize>()
            .ok()
    };
    Some((start(old)?, start(new)?))
}

fn intra_line_change_ranges(
    left: &str,
    right: &str,
) -> (Option<Range<usize>>, Option<Range<usize>>) {
    let left_chars = left.chars().collect::<Vec<_>>();
    let right_chars = right.chars().collect::<Vec<_>>();
    let prefix = left_chars
        .iter()
        .zip(&right_chars)
        .take_while(|(left, right)| left == right)
        .count();
    let max_suffix = left_chars
        .len()
        .saturating_sub(prefix)
        .min(right_chars.len().saturating_sub(prefix));
    let suffix = (0..max_suffix)
        .take_while(|offset| {
            left_chars[left_chars.len() - 1 - offset] == right_chars[right_chars.len() - 1 - offset]
        })
        .count();
    let range = |text: &str, char_count: usize| {
        let start = text
            .char_indices()
            .nth(prefix)
            .map_or(text.len(), |(index, _)| index);
        let end_char = char_count.saturating_sub(suffix);
        let end = text
            .char_indices()
            .nth(end_char)
            .map_or(text.len(), |(index, _)| index);
        (start < end).then_some(start..end)
    };
    (
        range(left, left_chars.len()),
        range(right, right_chars.len()),
    )
}

fn show_change_counts(ui: &mut egui::Ui, counts: LineChangeCounts) {
    let palette = theme::palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::SPACE.small;
        for (symbol, count, color) in [
            ("+", counts.added, palette.success),
            ("~", counts.modified, palette.info),
            ("-", counts.deleted, palette.error),
        ] {
            if count > 0 {
                ui.colored_label(color, format!("{symbol}{count}"));
            }
        }
    });
}

fn show_side_by_side_diff(ui: &mut egui::Ui, rows: &[DiffRow], style: &DiffStyle) {
    show_side_by_side_with_lines(ui, rows, style, &mut |_, _, _| {});
}
fn show_side_by_side_with_lines(
    ui: &mut egui::Ui,
    rows: &[DiffRow],
    style: &DiffStyle,
    line: &mut impl FnMut(&mut egui::Ui, usize, egui::Rect),
) {
    let available_width = diff_available_width(ui).max(2.0);
    let gap = ui.spacing().item_spacing.x.min(available_width / 4.0);
    let line_height = ui
        .text_style_height(&egui::TextStyle::Monospace)
        .max(ui.spacing().interact_size.y);
    let line_number_width = 42.0;
    let column_width = ((available_width - gap) / 2.0).max(1.0);
    let total_width = column_width * 2.0 + gap;
    let horizontal_padding = 2.0 * theme::SPACE.small;
    let side_text_width = (column_width - line_number_width - horizontal_padding).max(1.0);
    let full_text_width = (total_width - horizontal_padding).max(1.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for label in ["Previous", "Current"] {
            ui.add_sized(
                [column_width, line_height],
                egui::Label::new(egui::RichText::new(label).small().strong())
                    .halign(egui::Align::Min),
            );
        }
    });
    for row in rows {
        if let Some(cell) = &row.full {
            let galley = diff_cell_galley(ui, cell, style, full_text_width);
            let row_height = galley.size().y.max(line_height);
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(total_width, row_height), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, 0.0, style.background(cell.kind));
            show_diff_cell(ui, rect, cell, 0.0, galley, style);
            continue;
        }
        let left_galley = row
            .left
            .as_ref()
            .map(|cell| diff_cell_galley(ui, cell, style, side_text_width));
        let right_galley = row
            .right
            .as_ref()
            .map(|cell| diff_cell_galley(ui, cell, style, side_text_width));
        let row_height = left_galley
            .as_ref()
            .map_or(line_height, |galley| galley.size().y.max(line_height))
            .max(
                right_galley
                    .as_ref()
                    .map_or(line_height, |galley| galley.size().y.max(line_height)),
            );
        let (row_rect, _) =
            ui.allocate_exact_size(egui::vec2(total_width, row_height), egui::Sense::hover());
        let left_rect =
            egui::Rect::from_min_size(row_rect.min, egui::vec2(column_width, row_height));
        let right_rect = egui::Rect::from_min_size(
            egui::pos2(row_rect.left() + column_width + gap, row_rect.top()),
            egui::vec2(column_width, row_height),
        );
        for (cell, rect, galley) in [
            (row.left.as_ref(), left_rect, left_galley),
            (row.right.as_ref(), right_rect, right_galley),
        ] {
            if let Some(cell) = cell {
                ui.painter()
                    .rect_filled(rect, 0.0, style.background(cell.kind));
                show_diff_cell(ui, rect, cell, line_number_width, galley.unwrap(), style);
                if matches!(cell.kind, DiffLineKind::Added | DiffLineKind::Removed)
                    && let Some(index) = cell.source_row
                {
                    line(ui, index, rect);
                }
            } else {
                ui.painter()
                    .rect_filled(rect, 0.0, style.background(DiffLineKind::Context));
            }
        }
    }
}

fn diff_available_width(ui: &egui::Ui) -> f32 {
    ui.available_width().min(ui.clip_rect().width()).max(1.0)
}

fn diff_cell_galley(
    ui: &egui::Ui,
    cell: &DiffCell,
    style: &DiffStyle,
    max_width: f32,
) -> Arc<egui::Galley> {
    let mut job = diff_cell_job(cell, style);
    job.wrap.max_width = max_width;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

fn diff_cell_job(cell: &DiffCell, style: &DiffStyle) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    if let Some(changed) = &cell.changed {
        if changed.start > 0 {
            job.append(
                &cell.text[..changed.start],
                0.0,
                egui::TextFormat {
                    font_id: style.font.clone(),
                    color: style.color(cell.kind),
                    ..Default::default()
                },
            );
        }
        job.append(
            &cell.text[changed.clone()],
            0.0,
            egui::TextFormat {
                font_id: style.font.clone(),
                color: style.color(cell.kind),
                background: style.changed_background(cell.kind),
                italics: true,
                ..Default::default()
            },
        );
        if changed.end < cell.text.len() {
            job.append(
                &cell.text[changed.end..],
                0.0,
                egui::TextFormat {
                    font_id: style.font.clone(),
                    color: style.color(cell.kind),
                    ..Default::default()
                },
            );
        }
    } else {
        job.append(
            &cell.text,
            0.0,
            egui::TextFormat {
                font_id: style.font.clone(),
                color: style.color(cell.kind),
                ..Default::default()
            },
        );
    }
    job
}

fn show_diff_cell(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    cell: &DiffCell,
    line_number_width: f32,
    galley: Arc<egui::Galley>,
    style: &DiffStyle,
) {
    let inner = rect.shrink2(egui::vec2(theme::SPACE.small, 0.0));
    let number = cell.line.map_or_else(String::new, |line| line.to_string());
    if !number.is_empty() {
        let number_galley = ui.painter().layout_no_wrap(
            number,
            egui::TextStyle::Monospace.resolve(ui.style()),
            ui.visuals().weak_text_color(),
        );
        ui.painter()
            .galley(inner.min, number_galley, ui.visuals().weak_text_color());
    }
    let text_rect = egui::Rect::from_min_max(
        egui::pos2(
            (inner.left() + line_number_width).min(inner.right()),
            inner.top(),
        ),
        inner.max,
    );
    ui.painter()
        .galley(text_rect.left_top(), galley, style.color(cell.kind));
}

pub(super) fn show_panel(ui: &mut egui::Ui, input: Input<'_>, cache: &mut Cache) -> Output {
    if cache.commit_message != input.commit_message {
        cache.commit_message.clear();
        cache.commit_message.push_str(input.commit_message);
    }
    let mut output = Output::default();
    let palette = theme::palette(ui.ctx());
    egui::ScrollArea::vertical()
        .id_salt("git-page")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_enabled_ui(!input.busy, |ui| {
                right_action_row(ui, |ui| {
                    if input.snapshot.initialized {
                        for (label, hint, operation) in [
                            (
                                "Push",
                                "Send local commits to the configured remote.",
                                Operation::Push,
                            ),
                            (
                                "Pull",
                                "Fetch and fast-forward the current branch. Divergent branches are left unchanged.",
                                Operation::Pull,
                            ),
                            (
                                "Fetch",
                                "Download remote updates without changing working files.",
                                Operation::Fetch,
                            ),
                        ] {
                            let restores = matches!(operation, Operation::Pull);
                            let enabled = !input.dirty && (!restores || !input.snapshot.managed_overleaf);
                            let ahead = matches!(operation, Operation::Push).then(|| input.snapshot.ahead()).unwrap_or(0);
                            let response = if ahead > 0 && enabled {
                                ui.scope(|ui| {
                                    let accent = theme::palette(ui.ctx()).accent;
                                    let visuals = ui.visuals_mut();
                                    visuals.selection.bg_fill = accent;
                                    let foreground = if accent.intensity() > 0.5 { egui::Color32::BLACK } else { egui::Color32::WHITE };
                                    visuals.selection.stroke.color = foreground;
                                    visuals.widgets.inactive.fg_stroke.color = foreground;
                                    visuals.widgets.hovered.fg_stroke.color = foreground;
                                    visuals.widgets.active.fg_stroke.color = foreground;
                                    action_button_styled(ui, enabled, label, input.toolbar_style, true)
                                }).inner
                            } else {
                                action_button(ui, enabled, label, input.toolbar_style)
                            };
                            let hint = if ahead > 0 { format!("{hint} {ahead} local commit(s) ahead.") } else { hint.into() };
                            if response
                                .on_hover_text(hint)
                                .on_disabled_hover_text(if restores && input.snapshot.managed_overleaf { "Overleaf manages file updates in this workspace. Git can commit and push saved copies." } else { "Save editor changes before running this Git operation." })
                                .clicked()
                            {
                                output.operation = Some(operation);
                            }
                        }
                        let configure = action_button(ui, !input.local_copy_pending, "Configure Git…", input.toolbar_style)
                            .on_disabled_hover_text("Wait for Overleaf files to finish saving locally.");
                        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                        crate::desktop_test::observe("git.setup.open", &configure);
                        if configure.clicked() { output.setup = true; }
                    } else {
                        let setup = ui.add_enabled(!input.local_copy_pending, egui::Button::new("Set up Git…"))
                            .on_disabled_hover_text("Wait for Overleaf files to finish saving locally.");
                        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                        crate::desktop_test::observe("git.setup.open", &setup);
                        if setup.clicked() { output.setup = true; }
                    }
                    ui.with_layout(
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&input.snapshot.branch).strong(),
                                )
                                .truncate(),
                            );
                        },
                    );
                });
            });
            if input.local_copy_pending {
                ui.colored_label(palette.warning, "Wait for Overleaf files to finish saving locally before staging or committing.");
            } else if input.dirty {
                ui.colored_label(
                    palette.warning,
                    "Save editor changes before staging, committing or reverting. Git uses files on disk.",
                );
            }
            ui.add_space(theme::SPACE.content);
            ui.separator();
            if input.snapshot.initialized {
                let staged = input.snapshot.entries.staged;
                ui.add_enabled_ui(!input.busy, |ui| {
                    ui.spacing_mut().button_padding.y = 1.0;
                    ui.spacing_mut().interact_size.y = 20.0;
                    right_action_row(ui, |ui| {
                        if action_button(ui, !input.dirty && !input.local_copy_pending && input.snapshot.entries.stageable, "Stage all", input.toolbar_style)
                            .on_hover_text("Stage all working changes, excluding .tiptoptyp temporary files.")
                            .on_disabled_hover_text(if input.local_copy_pending { "Wait for Overleaf files to finish saving locally before staging or committing." } else { "Save editor changes before staging." }).clicked() {
                            output.operation = Some(Operation::StageAll);
                        }
                        if action_button(ui, staged > 0, "Unstage all", input.toolbar_style)
                            .on_hover_text("Remove all changes from the staging area. Keep all working files and edits.").clicked() {
                            output.operation = Some(Operation::UnstageAll);
                        }
                        if action_button(ui, !input.dirty && !input.snapshot.managed_overleaf && input.snapshot.entries.revertible, "Revert all", input.toolbar_style)
                            .on_hover_text("Discard unstaged changes and delete unstaged new files after confirmation. Keep staged changes.")
                            .on_disabled_hover_text(if input.snapshot.managed_overleaf { "Overleaf manages file updates in this workspace. Git can commit and push saved copies." } else { "Save editor changes before reverting." }).clicked() {
                            output.operation = Some(Operation::Revert(input.snapshot.entries.iter().filter(|entry| entry.revertible()).map(|entry| entry.path.clone()).collect()));
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.strong("Changes");
                            ui.add(egui::Label::new(egui::RichText::new(format!("{} files · {staged} staged", input.snapshot.entries.len())).weak()).truncate());
                        });
                    });
                    ui.add_space(theme::SPACE.small);
                    egui::ScrollArea::vertical()
                        .id_salt("git-changes")
                        .max_height(192.0)
                        .auto_shrink([false, true])
                        .show_rows(
                            ui,
                            change_row_height(ui),
                            input.snapshot.entries.len(),
                            |ui, rows| {
                                let buttons = ChangeButtons::for_ui(ui, input.toolbar_style, input.snapshot.managed_overleaf, input.local_copy_pending);
                                for row in rows {
                                    let entry = &input.snapshot.entries[row];
                                    #[cfg(test)]
                                    {
                                        output.rendered_change_rows += 1;
                                    }
                                    let selected = input.diff.is_some_and(|diff| {
                                        diff.selection.path == entry.path
                                    });
                                    let fill = if selected {
                                        palette.active_row
                                    } else if row % 2 == 0 {
                                        ui.visuals().faint_bg_color
                                    } else {
                                        egui::Color32::TRANSPARENT
                                    };
                                    egui::Frame::new()
                                        .fill(fill)
                                        .inner_margin(egui::Margin::symmetric(0, 1))
                                        .show(ui, |ui| {
                                            ui.push_id(&entry.path, |ui| {
                                                right_action_row(ui, |ui| {
                                                    if let Some(operation) =
                                                        buttons.show(ui, entry, input.dirty)
                                                    {
                                                        output.operation = Some(operation);
                                                    }
                                                    ui.with_layout(
                                                        egui::Layout::left_to_right(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            ui.add_space(theme::SPACE.small);
                                                            ui.add(
                                                                egui::Label::new(
                                                                    egui::RichText::new(format!(
                                                                        "{}{}",
                                                                        entry.index,
                                                                        entry.worktree
                                                                    ))
                                                                    .monospace()
                                                                    .color(if entry.staged() {
                                                                        palette.success
                                                                    } else {
                                                                        palette.warning
                                                                    }),
                                                                ),
                                                            )
                                                            .on_hover_text("Git status: staging area / working file. A added, M modified, D deleted, ? untracked.");
                                                            let file = ui.add(
                                                                egui::Label::new(entry.path.to_string_lossy())
                                                                    .truncate()
                                                                    .sense(egui::Sense::click()),
                                                            );
                                                            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                                                            if ui.is_rect_visible(file.interact_rect) {
                                                                crate::desktop_test::observe(
                                                                    &format!("git.file.{}", entry.path.display()),
                                                                    &file,
                                                                );
                                                            }
                                                            if file.double_clicked() {
                                                                // The row owns this asynchronous action, not
                                                                // a previously focused editor or terminal.
                                                                file.request_focus();
                                                                output.open_file_diff = Some(entry.path.clone());
                                                            }
                                                        },
                                                    );
                                                });
                                            });
                                        });
                                }
                                if input.snapshot.entries.is_empty() {
                                    ui.add_space(theme::SPACE.content);
                                    ui.colored_label(palette.success, "Working tree clean");
                                    ui.add_space(theme::SPACE.content);
                                }
                            },
                        );
                });
                if input.snapshot.entries.staged_private {
                    ui.colored_label(palette.warning, "Temporary .tiptoptyp files are already staged. Unstage all keeps these files out of the next commit.");
                }
                ui.add_space(theme::SPACE.content);
                show_diff(ui, input.diff, input.diff_style, cache, &mut output);
                ui.add_space(theme::SPACE.content);
                ui.separator();
                right_action_row(ui, |ui| {
                    let stage_all = staged == 0 && input.snapshot.entries.stageable;
                    if action_button(ui, !input.busy && !input.dirty && !input.local_copy_pending && (staged > 0 || stage_all) && !cache.commit_message.trim().is_empty(), if staged == 0 { "Stage and commit all" } else { "Commit staged changes" }, crate::settings::ToolbarStyle::Text)
                        .on_disabled_hover_text(if input.local_copy_pending { "Wait for Overleaf files to finish saving locally before staging or committing." } else { "Save editor changes and enter a commit message before committing." })
                        .clicked()
                    {
                        output.operation = Some(if stage_all {
                            Operation::StageAllAndCommit(cache.commit_message.clone())
                        } else {
                            Operation::Commit(cache.commit_message.clone())
                        });
                    }
                    let response = ui.add_enabled(
                        !input.busy,
                        egui::TextEdit::singleline(&mut cache.commit_message)
                            .hint_text("Describe your changes…")
                            .desired_width(ui.available_width().max(60.0)),
                    );
                    if response.changed() {
                        output.commit_message = Some(cache.commit_message.clone());
                    }
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    crate::desktop_test::observe("git.commit_message", &response);
                });
                if input.snapshot.history.trim().is_empty() || input.snapshot.history == "No commits yet" {
                    ui.label("Commit records your files locally. Push sends those commits to the remote.");
                }
                egui::CollapsingHeader::new("Recent commits").show(ui, |ui| {
                    ui.monospace(&input.snapshot.history);
                });
            }
            ui.separator();
            ui.horizontal(|ui| {
                if input.busy {
                    ui.spinner();
                }
                ui.add(
                    egui::Label::new(egui::RichText::new(input.message).color(if input.failed {
                        palette.error
                    } else {
                        palette.neutral
                    }))
                    .selectable(true),
                );
            });
        });
    output
}

fn show_diff(
    ui: &mut egui::Ui,
    diff: Option<&DiffView>,
    diff_style: GitDiffStyle,
    cache: &mut Cache,
    output: &mut Output,
) {
    let Some(diff) = diff else {
        return;
    };
    let palette = theme::palette(ui.ctx());
    let response = egui::Frame::group(ui.style())
        .inner_margin(theme::SPACE.content)
        .show(ui, |ui| {
            right_action_row(ui, |ui| {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.strong(diff.selection.kind.title());
                    ui.separator();
                    if let Some(Ok(content)) = &diff.content {
                        show_change_counts(ui, cache.diff_counts(&content.text));
                    }
                });
            });
            ui.add(
                egui::Label::new(
                    egui::RichText::new(diff.selection.path.to_string_lossy()).monospace(),
                )
                .truncate(),
            )
            .on_hover_text(diff.selection.path.display().to_string());
            ui.horizontal_wrapped(|ui| {
                ui.weak(diff.selection.kind.description());
                ui.separator();
                ui.weak(diff_style.label());
            });
            ui.separator();
            match &diff.content {
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Loading diff…");
                    });
                }
                Some(Err(error)) => {
                    ui.colored_label(palette.error, error.as_str());
                }
                Some(Ok(content)) if content.text.is_empty() => {
                    ui.label(diff.selection.kind.empty_message());
                }
                Some(Ok(content)) => {
                    egui::ScrollArea::vertical()
                        .id_salt((
                            "git-diff",
                            &diff.selection.path,
                            diff.selection.kind == DiffKind::Staged,
                        ))
                        .max_height(230.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| match diff_style {
                            GitDiffStyle::Unified => {
                                let galley =
                                    cache.diff_galley(ui, &content.text, diff_available_width(ui));
                                ui.add(egui::Label::new(galley).selectable(true).extend());
                            }
                            GitDiffStyle::SideBySide => {
                                let style = DiffStyle::from_ui(ui);
                                let model = cache.diff_model(&content.text);
                                show_side_by_side_diff(ui, &model.rows, &style);
                            }
                        });
                }
            }
        })
        .response;
    if diff.reveal {
        response.scroll_to_me(Some(egui::Align::Center));
        output.revealed = Some(diff.selection.clone());
    }
}

/// Reserve action columns from the right before allowing left-hand text to
/// consume the remaining width. Long paths can never displace the buttons.
fn right_action_row(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), contents);
    });
}

fn change_row_height(ui: &egui::Ui) -> f32 {
    (ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y)
        .max(ui.text_style_height(&egui::TextStyle::Body))
        .max(ui.text_style_height(&egui::TextStyle::Monospace))
        .max(ui.spacing().interact_size.y)
        .max(20.0)
        + 2.0
}

struct ChangeButtons {
    style: crate::settings::ToolbarStyle,
    managed_overleaf: bool,
    local_copy_pending: bool,
}
impl ChangeButtons {
    fn for_ui(
        _ui: &egui::Ui,
        style: crate::settings::ToolbarStyle,
        managed_overleaf: bool,
        local_copy_pending: bool,
    ) -> Self {
        Self {
            style,
            managed_overleaf,
            local_copy_pending,
        }
    }
    fn show(&self, ui: &mut egui::Ui, entry: &Entry, dirty: bool) -> Option<Operation> {
        let staged = entry.staged();
        let actions = if staged {
            [
                (
                    "Unstage",
                    true,
                    "Keep the working file and remove its staged changes.",
                    Operation::Unstage as fn(PathBuf) -> Operation,
                ),
                (
                    "Staged diff",
                    true,
                    "Show changes staged for the next commit.",
                    |path| Operation::Diff(path, DiffKind::Staged),
                ),
            ]
        } else {
            [
                (
                    "Stage",
                    !dirty && !self.local_copy_pending && entry.stageable(),
                    "Stage this file's working changes for the next commit.",
                    Operation::Stage as fn(PathBuf) -> Operation,
                ),
                (
                    "Diff",
                    entry.unstaged(),
                    "Show this file's unstaged working changes.",
                    |path| Operation::Diff(path, DiffKind::WorkingTree),
                ),
            ]
        };
        let mut selected = None;
        let revert = (
            "Revert",
            !dirty && !self.managed_overleaf && entry.revertible(),
            "Discard unstaged changes or delete this unstaged new file after confirmation. Keep staged changes.",
            (|path| Operation::Revert(vec![path])) as fn(PathBuf) -> Operation,
        );
        for (label, enabled, hint, operation) in actions.into_iter().chain([revert]) {
            let response = action_button(ui, enabled, label, self.style);
            if response.on_hover_text(format!("{label}: {hint}")).on_disabled_hover_text(if label == "Stage" && self.local_copy_pending { "Wait for Overleaf files to finish saving locally before staging or committing." } else if label == "Revert" && self.managed_overleaf { "Overleaf manages file updates in this workspace. Git can commit and push saved copies." } else { hint }).clicked() {
                selected = Some(operation(entry.path.clone()));
            }
        }
        selected
    }
}

/// Reuse identical geometry and colors, optionally attaching changed-line controls.
pub(crate) fn show_colored_diff_with_lines(
    ui: &mut egui::Ui,
    content: &str,
    diff_style: GitDiffStyle,
    mut line: impl FnMut(&mut egui::Ui, usize, egui::Rect),
) {
    let style = DiffStyle::from_ui(ui);
    match diff_style {
        GitDiffStyle::Unified => {
            let mut layout = style.layout_job(content);
            layout.wrap.max_width = diff_available_width(ui);
            let galley = ui.fonts_mut(|fonts| fonts.layout_job(layout));
            let response = ui.add(egui::Label::new(galley.clone()).selectable(true).extend());
            let mut visual = 0;
            let mut source_row = 0;
            for raw in content.split_inclusive('\n') {
                let start = visual;
                while visual < galley.rows.len() {
                    let end = galley.rows[visual].ends_with_newline;
                    visual += 1;
                    if end {
                        break;
                    }
                }
                if matches!(raw.as_bytes().first(), Some(b' ' | b'+' | b'-')) {
                    if raw.starts_with(['+', '-']) && start < visual {
                        let min = galley.rows[start].rect().min + response.rect.min.to_vec2();
                        let max = galley.rows[visual - 1].rect().max + response.rect.min.to_vec2();
                        line(
                            ui,
                            source_row,
                            egui::Rect::from_min_max(min, egui::pos2(response.rect.right(), max.y)),
                        );
                    }
                    source_row += 1;
                }
            }
        }
        GitDiffStyle::SideBySide => {
            let rows = side_by_side_rows(content);
            show_side_by_side_with_lines(ui, &rows, &style, &mut line);
        }
    }
}

fn action_button(
    ui: &mut egui::Ui,
    enabled: bool,
    label: &str,
    style: crate::settings::ToolbarStyle,
) -> egui::Response {
    action_button_styled(ui, enabled, label, style, false)
}

fn action_button_styled(
    ui: &mut egui::Ui,
    enabled: bool,
    label: &str,
    style: crate::settings::ToolbarStyle,
    selected: bool,
) -> egui::Response {
    use crate::app::icons::{self, UiIcon};
    let icon = match label {
        "Push" => UiIcon::Push,
        "Pull" => UiIcon::Pull,
        "Fetch" => UiIcon::Fetch,
        "Configure Git…" => UiIcon::Spanner,
        "Stage" | "Stage all" => UiIcon::Stage,
        "Unstage" | "Unstage all" => UiIcon::Unstage,
        "Revert" | "Revert all" => UiIcon::Revert,
        "Diff" | "Staged diff" => UiIcon::Diff,
        _ => UiIcon::Commit,
    };
    let response = icons::toolbar_button(ui, enabled, selected, icon, label, style, false);
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    if let Some(id) = match label {
        "Stage all" => Some("git.stage_all"),
        "Unstage all" => Some("git.unstage_all"),
        "Commit staged changes" | "Stage and commit all" => Some("git.commit"),
        "Push" => Some("git.push"),
        "Pull" => Some("git.pull"),
        "Fetch" => Some("git.fetch"),
        "Revert" => Some("git.revert"),
        _ => None,
    } {
        crate::desktop_test::observe(id, &response);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{
        Harness,
        kittest::{NodeT as _, Queryable as _},
    };

    #[test]
    fn setup_and_configure_emit_a_review_request_without_initializing_or_mutating() {
        for initialized in [false, true] {
            let snapshot = Snapshot {
                initialized,
                ..Snapshot::default()
            };
            let mut harness = Harness::builder()
                .with_size(egui::vec2(500.0, 400.0))
                .build_ui_state(
                    move |ui, state: &mut (Cache, bool, bool)| {
                        let output = show_panel(
                            ui,
                            Input {
                                toolbar_style: crate::settings::ToolbarStyle::Icons,
                                snapshot: &snapshot,
                                message: "",
                                commit_message: "",
                                failed: false,
                                diff: None,
                                diff_style: GitDiffStyle::Unified,
                                busy: false,
                                dirty: false,
                                local_copy_pending: false,
                            },
                            &mut state.0,
                        );
                        state.1 |= output.setup;
                        state.2 |= output.operation.is_some();
                    },
                    (Cache::default(), false, false),
                );
            harness.run();
            harness
                .get_by_label(if initialized {
                    "Configure Git…"
                } else {
                    "Set up Git…"
                })
                .click();
            harness.run();
            assert!(harness.state().1);
            assert!(!harness.state().2, "setup must first open a review form");
        }
    }

    #[test]
    fn overleaf_backups_allow_staging_but_never_restore_sources_behind_the_model() {
        let snapshot = Snapshot {
            initialized: true,
            managed_overleaf: true,
            entries: vec![Entry {
                path: "main.typ".into(),
                index: ' ',
                worktree: 'M',
            }]
            .into(),
            ..Snapshot::default()
        };
        let mut harness = Harness::builder()
            .with_size(egui::vec2(560.0, 600.0))
            .build_ui_state(
                move |ui, cache| {
                    let _ = show_panel(
                        ui,
                        Input {
                            toolbar_style: crate::settings::ToolbarStyle::Text,
                            snapshot: &snapshot,
                            message: "",
                            commit_message: "",
                            failed: false,
                            diff: None,
                            diff_style: GitDiffStyle::Unified,
                            busy: false,
                            dirty: false,
                            local_copy_pending: false,
                        },
                        cache,
                    );
                },
                Cache::default(),
            );
        harness.run();
        for label in ["Pull", "Revert all", "Revert"] {
            assert!(
                harness.get_by_label(label).accesskit_node().is_disabled(),
                "{label}"
            );
        }
        for label in ["Stage all", "Stage", "Fetch", "Push", "Configure Git…"] {
            assert!(
                !harness.get_by_label(label).accesskit_node().is_disabled(),
                "{label}"
            );
        }
    }

    #[test]
    fn incomplete_local_copy_disables_setup_staging_and_commit_without_disabling_fetch_or_push() {
        let snapshot = Snapshot {
            initialized: true,
            managed_overleaf: true,
            entries: vec![Entry {
                path: "main.typ".into(),
                index: ' ',
                worktree: 'M',
            }]
            .into(),
            ..Snapshot::default()
        };
        let mut harness = Harness::builder()
            .with_size(egui::vec2(560.0, 600.0))
            .build_ui_state(
                move |ui, cache| {
                    let _ = show_panel(
                        ui,
                        Input {
                            toolbar_style: crate::settings::ToolbarStyle::Text,
                            snapshot: &snapshot,
                            message: "",
                            commit_message: "Backup",
                            failed: false,
                            diff: None,
                            diff_style: GitDiffStyle::Unified,
                            busy: false,
                            dirty: false,
                            local_copy_pending: true,
                        },
                        cache,
                    );
                },
                Cache::default(),
            );
        harness.run();
        for label in [
            "Stage all",
            "Stage",
            "Stage and commit all",
            "Configure Git…",
        ] {
            assert!(
                harness.get_by_label(label).accesskit_node().is_disabled(),
                "{label}"
            );
        }
        for label in ["Fetch", "Push"] {
            assert!(
                !harness.get_by_label(label).accesskit_node().is_disabled(),
                "{label}"
            );
        }
        assert!(
            harness
                .query_by_label(
                    "Wait for Overleaf files to finish saving locally before staging or committing."
                )
                .is_some()
        );
    }

    #[test]
    fn file_rows_open_the_diff_only_on_double_click_even_with_unsaved_buffers() {
        for (index, worktree) in [
            (' ', 'M'),
            ('M', ' '),
            ('A', ' '),
            ('?', '?'),
            (' ', 'D'),
            ('U', 'U'),
        ] {
            let snapshot = Snapshot {
                initialized: true,
                entries: vec![Entry {
                    path: "chapter.typ".into(),
                    index,
                    worktree,
                }]
                .into(),
                ..Default::default()
            };
            let mut harness = Harness::builder()
                .with_step_dt(1.0 / 60.0)
                .with_max_steps(30)
                .with_size(egui::vec2(560.0, 800.0))
                .build_ui_state(
                    move |ui, state: &mut (Cache, Option<PathBuf>)| {
                        let output = show_panel(
                            ui,
                            Input {
                                toolbar_style: crate::settings::ToolbarStyle::Icons,
                                snapshot: &snapshot,
                                message: "Ready",
                                commit_message: "",
                                failed: false,
                                diff: None,
                                diff_style: GitDiffStyle::Unified,
                                busy: false,
                                dirty: true,
                                local_copy_pending: false,
                            },
                            &mut state.0,
                        );
                        if output.open_file_diff.is_some() {
                            state.1 = output.open_file_diff;
                        }
                    },
                    (Cache::default(), None),
                );
            harness.run();
            let previous_focus = egui::Id::new("previous-terminal-focus");
            harness
                .ctx
                .memory_mut(|memory| memory.request_focus(previous_focus));
            let point = harness.get_by_label("chapter.typ").rect().center();
            harness.event(egui::Event::PointerMoved(point));
            harness.run();
            for click in 0..2 {
                for pressed in [true, false] {
                    harness.event(egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                    harness.step();
                }
                assert_eq!(
                    state_path(&harness),
                    if click == 0 {
                        None
                    } else {
                        Some(PathBuf::from("chapter.typ"))
                    }
                );
                if click == 1 {
                    assert!(harness.get_by_label("chapter.typ").is_focused());
                }
            }
        }

        fn state_path(harness: &Harness<'_, (Cache, Option<PathBuf>)>) -> Option<PathBuf> {
            harness.state().1.clone()
        }
    }

    #[test]
    fn commit_action_uses_unstaged_fallback_but_respects_staged_dirty_busy_and_empty_states() {
        for (staged, unstaged, dirty, busy, message, allowed) in [
            (false, true, false, false, "Commit", true),
            (true, true, false, false, "Commit", true),
            (false, true, true, false, "Commit", false),
            (false, true, false, true, "Commit", false),
            (false, true, false, false, " \n", false),
            (false, false, false, false, "Commit", false),
        ] {
            let snapshot = Snapshot {
                initialized: true,
                entries: if staged || unstaged {
                    vec![Entry {
                        path: "main.typ".into(),
                        index: if staged { 'M' } else { ' ' },
                        worktree: if unstaged { 'M' } else { ' ' },
                    }]
                    .into()
                } else {
                    Default::default()
                },
                ..Default::default()
            };
            let mut harness = Harness::builder()
                .with_size(egui::vec2(560.0, 800.0))
                .build_ui_state(
                    move |ui, state: &mut (Cache, Option<Operation>)| {
                        let output = show_panel(
                            ui,
                            Input {
                                toolbar_style: crate::settings::ToolbarStyle::Icons,
                                snapshot: &snapshot,
                                message: "Ready",
                                commit_message: message,
                                failed: false,
                                diff: None,
                                diff_style: GitDiffStyle::Unified,
                                busy,
                                dirty,
                                local_copy_pending: false,
                            },
                            &mut state.0,
                        );
                        if output.operation.is_some() {
                            state.1 = output.operation;
                        }
                    },
                    (Cache::default(), None),
                );
            harness.run_steps(3);
            let label = if !staged {
                "Stage and commit all"
            } else {
                "Commit staged changes"
            };
            assert!(
                harness.output().shapes.iter().any(|clipped| {
                    matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.job.text == label)
                }),
                "commit action should visibly include {label:?} even in icon toolbar mode"
            );
            harness.get_by_label(label).click();
            harness.run_steps(3);
            assert_eq!(
                harness.state().1.is_some(),
                allowed,
                "{staged}/{unstaged}/{dirty}/{busy}/{message:?}"
            );
            if allowed {
                assert_eq!(
                    matches!(harness.state().1, Some(Operation::StageAllAndCommit(_))),
                    !staged
                );
            }
        }
    }

    #[test]
    fn revert_controls_disable_while_busy_dirty_or_only_staged() {
        for (dirty, busy, worktree) in [(true, false, 'M'), (false, true, 'M'), (false, false, ' ')]
        {
            let snapshot = Snapshot {
                initialized: true,
                entries: vec![Entry {
                    path: "main.typ".into(),
                    index: 'M',
                    worktree,
                }]
                .into(),
                ..Default::default()
            };
            let mut harness = Harness::builder()
                .with_size(egui::vec2(560.0, 800.0))
                .build_ui_state(
                    move |ui, state: &mut (Cache, Option<Operation>)| {
                        let output = show_panel(
                            ui,
                            Input {
                                toolbar_style: crate::settings::ToolbarStyle::Icons,
                                snapshot: &snapshot,
                                message: "Ready",
                                commit_message: "",
                                failed: false,
                                diff: None,
                                diff_style: GitDiffStyle::Unified,
                                busy,
                                dirty,
                                local_copy_pending: false,
                            },
                            &mut state.0,
                        );
                        if output.operation.is_some() {
                            state.1 = output.operation;
                        }
                    },
                    (Cache::default(), None),
                );
            harness.run_steps(3);
            for label in ["Revert", "Revert all"] {
                harness.get_by_label(label).click();
                harness.run_steps(3);
                assert!(harness.state().1.is_none());
            }
        }
    }

    #[test]
    fn side_by_side_rows_pair_replacements_and_keep_git_headers_full_width() {
        let rows = side_by_side_rows(
            "diff --git a/main.typ b/main.typ\n--- a/main.typ\n+++ b/main.typ\n@@ -1,3 +1,3 @@\n context\n-old\n+new\n tail\n",
        );
        assert_eq!(
            rows[0].full.as_ref().map(|cell| cell.kind),
            Some(DiffLineKind::Meta)
        );
        assert_eq!(
            rows[3].full.as_ref().map(|cell| cell.kind),
            Some(DiffLineKind::Hunk)
        );
        let replacement = rows
            .iter()
            .find(|row| {
                row.left
                    .as_ref()
                    .is_some_and(|cell| cell.kind == DiffLineKind::Removed)
            })
            .expect("replacement row");
        assert_eq!(replacement.left.as_ref().unwrap().text, "old");
        assert_eq!(replacement.right.as_ref().unwrap().text, "new");
        assert_eq!(replacement.left.as_ref().unwrap().line, Some(2));
        assert_eq!(replacement.right.as_ref().unwrap().line, Some(2));
        assert_eq!(
            replacement.left.as_ref().unwrap().kind,
            DiffLineKind::Removed
        );
        assert_eq!(
            replacement.right.as_ref().unwrap().kind,
            DiffLineKind::Added
        );
    }

    #[test]
    fn hunk_line_starts_accept_single_line_ranges() {
        assert_eq!(hunk_line_starts("@@ -8 +12 @@"), Some((8, 12)));
        assert_eq!(hunk_line_starts("@@ -8,2 +12,4 @@"), Some((8, 12)));
        assert_eq!(hunk_line_starts("not a hunk"), None);
    }

    #[test]
    fn intra_line_change_ranges_ignore_shared_prefix_and_suffix() {
        assert_eq!(
            intra_line_change_ranges("keep old value", "keep new value"),
            (Some(5..8), Some(5..8))
        );
        assert_eq!(intra_line_change_ranges("same", "same"), (None, None));
        assert_eq!(
            intra_line_change_ranges("old", "new text"),
            (Some(0..3), Some(0..8))
        );
    }

    #[test]
    fn long_diff_cells_wrap_to_their_available_width() {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(320.0, 200.0))
            .build_ui_state(
                |ui, heights: &mut Option<(f32, f32)>| {
                    let style = DiffStyle::from_ui(ui);
                    let cell = DiffCell {
                        text: "a-really-long-unbroken-source-token-that-must-wrap".to_owned(),
                        kind: DiffLineKind::Added,
                        line: Some(1),
                        changed: None,
                        source_row: None,
                    };
                    let narrow = diff_cell_galley(ui, &cell, &style, 80.0);
                    let wide = diff_cell_galley(ui, &cell, &style, 800.0);
                    *heights = Some((narrow.size().y, wide.size().y));
                },
                None,
            );
        harness.run();
        let (narrow, wide) = harness.state().expect("layout heights");
        assert!(
            narrow > wide,
            "narrow diff cells should wrap: {narrow} <= {wide}"
        );
    }

    #[test]
    fn read_only_panel_view_emits_a_typed_action_without_an_io_handle() {
        let snapshot = Snapshot {
            branch: "main".into(),
            initialized: true,
            ..Default::default()
        };
        let mut harness = Harness::builder()
            .with_size(egui::vec2(500.0, 300.0))
            .build_ui_state(
                move |ui, state: &mut (Cache, Option<Operation>)| {
                    let output = show_panel(
                        ui,
                        Input {
                            toolbar_style: crate::settings::ToolbarStyle::Icons,
                            snapshot: &snapshot,
                            message: "Ready",
                            commit_message: "",
                            failed: false,
                            diff: None,
                            diff_style: GitDiffStyle::Unified,
                            busy: false,
                            dirty: false,
                            local_copy_pending: false,
                        },
                        &mut state.0,
                    );
                    if output.operation.is_some() {
                        state.1 = output.operation;
                    }
                },
                (Cache::default(), None),
            );
        harness.run();
        harness.get_by_label("Fetch").click();
        harness.run();
        assert!(matches!(harness.state().1, Some(Operation::Fetch)));
    }
}
