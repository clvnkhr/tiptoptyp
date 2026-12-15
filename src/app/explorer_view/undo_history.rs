//! Branching undo history as compact lanes of buttons, with no visible labels.
use super::super::history_diff;
use crate::{document::DocumentKey, theme};
use eframe::egui::{self, Pos2, Rect, Sense, Stroke, Vec2};
use std::{ops::Range, time::SystemTime};
use tiptoptyp_core::editor_history::HistoryEntry;

const ROW_STEP: f32 = 24.0;
const LANE_STEP: f32 = 22.0;
const HIT_SIZE: f32 = 20.0;
const PADDING: f32 = 4.0;

fn history_timestamp(timestamp: Option<SystemTime>) -> String {
    timestamp.map_or_else(
        || "Timestamp unavailable".to_owned(),
        super::super::version_history::timestamp,
    )
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Position {
    row: usize,
    lane: usize,
}

impl Position {
    fn hit_rect(self, origin: Pos2) -> Rect {
        let center = origin
            + Vec2::new(
                PADDING + HIT_SIZE * 0.5 + self.lane as f32 * LANE_STEP,
                PADDING + HIT_SIZE * 0.5 + self.row as f32 * ROW_STEP,
            );
        Rect::from_center_size(center, Vec2::splat(HIT_SIZE))
    }
}

struct Layout {
    positions: Vec<Position>,
    rows: Vec<usize>,
    first_children: Vec<Option<usize>>,
    lanes: usize,
}

impl Layout {
    fn new(entries: &[HistoryEntry]) -> Self {
        let mut first_children = vec![None; entries.len()];
        let mut siblings = vec![None; entries.len()];
        for entry in entries.iter().rev() {
            if let Some(parent) = entry.parent {
                siblings[entry.index] = first_children[parent].replace(entry.index);
            }
        }

        let mut positions = vec![Position::default(); entries.len()];
        let mut rows = Vec::with_capacity(entries.len());
        let mut pending = vec![(0, 0)];
        let mut lanes = 1;
        while let Some((index, lane)) = pending.pop() {
            positions[index] = Position {
                row: rows.len(),
                lane,
            };
            rows.push(index);
            lanes = lanes.max(lane + 1);

            // Draw older siblings on side lanes before the latest child
            // continues the parent's lane. Each side tree then occupies a
            // disjoint interval and its lane can be reused by the next sibling.
            let start = pending.len();
            let mut child = first_children[index];
            while let Some(index) = child {
                child = siblings[index];
                pending.push((index, lane + usize::from(child.is_some())));
            }
            pending[start..].reverse();
        }

        Self {
            positions,
            rows,
            first_children,
            lanes,
        }
    }

    fn size(&self) -> Vec2 {
        Vec2::new(
            (self.lanes - 1) as f32 * LANE_STEP,
            (self.rows.len() - 1) as f32 * ROW_STEP,
        ) + Vec2::splat(HIT_SIZE + 2.0 * PADDING)
    }

    fn visible_rows(&self, origin: Pos2, viewport: Rect) -> Range<usize> {
        if !viewport.is_positive() {
            return 0..0;
        }
        // One extra row in each direction keeps Tab and Shift+Tab traversal
        // connected at the viewport edges. Only visible rows are painted.
        let start = ((viewport.top() - origin.y - PADDING) / ROW_STEP).floor() as usize;
        let end = ((viewport.bottom() - origin.y - PADDING) / ROW_STEP).ceil() as usize;
        start.saturating_sub(1).min(self.rows.len())..end.saturating_add(1).min(self.rows.len())
    }

    fn neighbor(&self, entries: &[HistoryEntry], index: usize, key: egui::Key) -> Option<usize> {
        let row = self.positions[index].row;
        match key {
            egui::Key::ArrowUp => row.checked_sub(1).map(|row| self.rows[row]),
            egui::Key::ArrowDown => self.rows.get(row + 1).copied(),
            egui::Key::ArrowLeft => entries[index].parent,
            egui::Key::ArrowRight => self.first_children[index],
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct FollowCurrent {
    key: DocumentKey,
    sequence: u64,
    position: Position,
    viewport_size: Vec2,
    frame: u64,
}

impl FollowCurrent {
    fn needs_scroll(self, previous: Option<Self>) -> bool {
        previous.is_none_or(|previous| {
            previous.key != self.key
                || previous.sequence != self.sequence
                || previous.position != self.position
                || previous.viewport_size != self.viewport_size
                || self.frame.saturating_sub(previous.frame) > 1
        })
    }
}

fn usable_viewport(ui: &egui::Ui, size: Vec2) -> (Rect, Vec2) {
    let clip = ui.clip_rect();
    let scroll = ui.spacing().scroll;
    let floating = if scroll.floating {
        (scroll.bar_width + scroll.bar_outer_margin - scroll.allocated_width()).max(0.0)
    } else {
        0.0
    };
    let obscured = Vec2::new(
        if size.y > clip.height() {
            floating
        } else {
            0.0
        },
        if size.x > clip.width() { floating } else { 0.0 },
    );
    (Rect::from_min_max(clip.min, clip.max - obscured), obscured)
}

fn reveal(ui: &egui::Ui, hit_rect: Rect, viewport: Rect, obscured: Vec2) {
    if !viewport.contains_rect(hit_rect) && viewport.is_positive() {
        ui.scroll_to_rect_animation(
            Rect::from_min_max(hit_rect.min, hit_rect.max + obscured),
            None,
            egui::style::ScrollAnimation::none(),
        );
    }
}

#[derive(Default)]
pub(super) struct Outcome {
    pub restore: Option<(DocumentKey, usize)>,
    pub compare: Option<history_diff::Selection>,
    pub comparison_bottom: Option<f32>,
    pub focused: bool,
}

pub(super) fn show(ui: &mut egui::Ui, history: Option<super::History<'_>>) -> Outcome {
    let Some(super::History {
        document,
        comparison,
    }) = history
    else {
        return empty(ui);
    };
    let entries: Vec<_> = document.history_entries().collect();
    let Some(current) = entries.iter().find(|entry| entry.current) else {
        return empty(ui);
    };

    let key = document.key();
    let graph_id = ui.make_persistent_id(("history-graph", key.owner, key.epoch));
    let node_id = |index: usize| graph_id.with(entries[index].sequence);
    let graph = Layout::new(&entries);
    let size = graph.size();
    let (viewport, obscured) = usable_viewport(ui, size);
    let (_, bounds) = ui.allocate_space(size + obscured);
    let origin = bounds.min;
    let visible = graph.visible_rows(origin, viewport);

    let follow = FollowCurrent {
        key,
        sequence: current.sequence,
        position: graph.positions[current.index],
        viewport_size: viewport.size(),
        frame: ui.ctx().cumulative_frame_nr(),
    };
    let follow_id = ui.make_persistent_id("undo-history-follow");
    let previous = ui.data_mut(|data| {
        let previous = data.get_temp(follow_id);
        data.insert_temp(follow_id, follow);
        previous
    });
    if follow.needs_scroll(previous) {
        reveal(ui, follow.position.hit_rect(origin), viewport, obscured);
    }

    let focused_id = ui.memory(|memory| memory.focused());
    let keyboard_focus = focused_id.and_then(|id| {
        graph
            .rows
            .iter()
            .copied()
            .find(|&index| node_id(index) == id)
    });
    let keyboard_destination = keyboard_focus.and_then(|index| {
        let direction = ui.input_mut(|input| {
            let (event, direction) =
                input.events.iter().enumerate().find_map(|(event, input)| {
                    let egui::Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        ..
                    } = input
                    else {
                        return None;
                    };
                    (!modifiers.any()
                        && matches!(
                            key,
                            egui::Key::ArrowUp
                                | egui::Key::ArrowDown
                                | egui::Key::ArrowLeft
                                | egui::Key::ArrowRight
                        ))
                    .then_some((event, *key))
                })?;
            input.events.remove(event);
            Some(direction)
        })?;
        graph.neighbor(&entries, index, direction)
    });
    if let Some(index) = keyboard_destination {
        ui.memory_mut(|memory| memory.request_focus(node_id(index)));
        reveal(
            ui,
            graph.positions[index].hit_rect(origin),
            viewport,
            obscured,
        );
    }

    let painter = ui.painter().with_clip_rect(viewport);
    let palette = theme::palette(ui.ctx());
    let accent = palette.accent;
    let regular = ui.visuals().widgets.inactive.fg_stroke.color;
    let branch = Stroke::new(1.25, regular.gamma_multiply(0.5));
    for entry in &entries {
        if let Some(parent) = entry.parent {
            let (start, end) = edge(&graph, parent, entry.index, origin);
            paint_segment(&painter, [start, end], branch);
        }
    }

    let mut ancestry = vec![false; entries.len()];
    let active = Stroke::new(1.5, accent);
    let mut index = current.index;
    ancestry[index] = true;
    while let Some(parent) = entries[index].parent {
        ancestry[parent] = true;
        let (start, end) = edge(&graph, parent, index, origin);
        let parent_center = graph.positions[parent].hit_rect(origin).center();
        if start != parent_center {
            paint_segment(&painter, [parent_center, start], active);
        }
        paint_segment(&painter, [start, end], active);
        index = parent;
    }

    let rows = graph.rows[visible.clone()].iter().copied();
    let overscroll_focus = keyboard_destination
        .or(keyboard_focus)
        .filter(|&index| !visible.contains(&graph.positions[index].row));
    let mut outcome = Outcome::default();
    for index in rows.chain(overscroll_focus) {
        let entry = entries[index];
        let rect = graph.positions[index].hit_rect(origin);
        let response = ui
            .interact(rect, node_id(index), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        outcome.focused |= response.has_focus();
        if response.has_focus() {
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    response.id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                )
            });
        }
        if response.gained_focus() {
            reveal(ui, rect, viewport, obscured);
        }
        if response.clicked() && !entry.current {
            outcome.restore = Some((key, index));
        }

        if rect.intersects(viewport) {
            let menu_visible = entries.len() > 1
                && response
                    .context_menu(|ui| {
                        let button = ui.button("Compare versions…");
                        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                        crate::desktop_test::observe("explorer.undo_history.compare", &button);
                        if button.clicked() {
                            outcome.compare =
                                history_diff::Selection::initial(key, &entries, *current, entry);
                            ui.close();
                        }
                    })
                    .is_some();
            let side = comparison.and_then(|selection| selection.side(key, entry));
            let mut timestamp = history_timestamp(entry.timestamp);
            if let Some(side) = side {
                timestamp = format!("{} · {timestamp}", side.title());
            }
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::SelectableLabel,
                    response.enabled(),
                    entry.current,
                    &timestamp,
                )
            });
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            if viewport.contains_rect(rect) {
                crate::desktop_test::observe(&format!("explorer.undo_history.{index}"), &response);
                if entry.current {
                    crate::desktop_test::observe("explorer.undo_history.current", &response);
                }
                if let Some(side) = side {
                    let name = match side {
                        history_diff::Side::Earlier => "explorer.undo_history.earlier",
                        history_diff::Side::Later => "explorer.undo_history.later",
                        history_diff::Side::Both => "explorer.undo_history.both",
                    };
                    crate::desktop_test::observe(name, &response);
                }
            }
            if let Some(side) = side {
                let bottom = rect.intersect(viewport).bottom();
                outcome.comparison_bottom =
                    Some(outcome.comparison_bottom.map_or(bottom, |y| y.max(bottom)));
                paint_comparison(
                    &painter,
                    &response,
                    side,
                    entry.current,
                    palette,
                    theme::syntax_palette(ui.ctx())
                        .editor_background
                        .to_opaque(),
                );
            } else {
                paint_node(
                    &painter,
                    &response,
                    entry,
                    ancestry[index],
                    accent,
                    regular,
                    ui.visuals().panel_fill,
                );
            }
            if !menu_visible && response.hovered() {
                super::native_hover_text(response, timestamp);
            }
        }
    }
    outcome
}

fn empty(ui: &mut egui::Ui) -> Outcome {
    ui.label(
        egui::RichText::new("No edits yet")
            .size(theme::TYPE.supporting)
            .weak(),
    );
    Outcome::default()
}

fn edge(graph: &Layout, parent: usize, child: usize, origin: Pos2) -> (Pos2, Pos2) {
    let start = graph.positions[parent].hit_rect(origin).center();
    let end = graph.positions[child].hit_rect(origin).center();
    // The shared spine is the vertical line to the latest child. Older
    // branches leave it above their first node, without crossing other lanes.
    if start.x == end.x {
        (start, end)
    } else {
        (Pos2::new(start.x, end.y - ROW_STEP * 0.5), end)
    }
}

fn paint_segment(painter: &egui::Painter, segment: [Pos2; 2], stroke: Stroke) {
    if Rect::from_two_pos(segment[0], segment[1])
        .expand(stroke.width)
        .intersects(painter.clip_rect())
    {
        painter.line_segment(segment, stroke);
    }
}

// Keep the same hit area and connector center. The outside ring identifies
// the live edit independently of either side of the read-only comparison.
fn paint_comparison(
    painter: &egui::Painter,
    response: &egui::Response,
    side: history_diff::Side,
    current: bool,
    palette: theme::Palette,
    background: egui::Color32,
) {
    use history_diff::Side;
    let center = response.rect.center();
    let color = side.color(palette);
    let active = response.hovered() || response.has_focus();
    painter.circle(
        center,
        7.0,
        background,
        Stroke::new(if active { 2.5 } else { 1.75 }, color),
    );
    if current {
        painter.circle_stroke(center, 9.6, Stroke::new(1.5, palette.accent));
    }
    let pen = Stroke::new(2.0, color);
    let middle = center - Vec2::new(0., if side == Side::Both { 1.6 } else { 0. });
    painter.hline(middle.x - 3.6..=middle.x + 3.6, middle.y, pen);
    if side != Side::Earlier {
        let half = if side == Side::Both { 2.4 } else { 3.6 };
        painter.vline(middle.x, middle.y - half..=middle.y + half, pen);
    }
    if side == Side::Both {
        painter.hline(center.x - 3.6..=center.x + 3.6, center.y + 3.4, pen);
    }
}

fn paint_node(
    painter: &egui::Painter,
    response: &egui::Response,
    entry: HistoryEntry,
    on_active_path: bool,
    accent: egui::Color32,
    regular: egui::Color32,
    background: egui::Color32,
) {
    let center = response.rect.center();
    let color = if on_active_path { accent } else { regular };
    let root = entry.parent.is_none();
    if entry.current {
        painter.circle(center, 7.0, background, Stroke::new(1.5, accent));
        painter.circle_filled(center, 3.5, accent);
    } else if root {
        painter.circle(center, 4.5, background, Stroke::new(1.5, color));
    } else {
        painter.circle(center, 4.5, color, Stroke::new(1.0, background));
    }
    if response.hovered() || response.has_focus() {
        painter.circle_stroke(center, 9.0, Stroke::new(1.25, color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{DocumentKind, DocumentSession};
    use egui_kittest::Harness;
    use tiptoptyp_core::document::WindowSessionId;

    #[test]
    fn sibling_branches_reuse_a_lane_without_crossing_its_nodes() {
        //    0
        //    ├─ 1
        //    │  ├─ 4
        //    │  5
        //    ├─ 2
        //    3
        let entries = [None, Some(0), Some(0), Some(0), Some(1), Some(1)]
            .into_iter()
            .enumerate()
            .map(|(index, parent)| HistoryEntry {
                index,
                parent,
                current: index == 5,
                sequence: index as u64,
                timestamp: None,
            })
            .collect::<Vec<_>>();
        let layout = Layout::new(&entries);
        assert_eq!(layout.rows, [0, 1, 4, 5, 2, 3]);
        assert_eq!(layout.lanes, 3);
        assert_eq!(
            layout
                .positions
                .iter()
                .map(|node| node.lane)
                .collect::<Vec<_>>(),
            [0, 1, 1, 0, 2, 1]
        );
        let fork = edge(&layout, 0, 2, Pos2::ZERO);
        let last_earlier = layout.positions[5].hit_rect(Pos2::ZERO);
        assert!(last_earlier.bottom() < fork.0.y);
        assert_eq!(layout.neighbor(&entries, 5, egui::Key::ArrowDown), Some(2));
        assert_eq!(layout.neighbor(&entries, 5, egui::Key::ArrowLeft), Some(1));
        assert_eq!(layout.neighbor(&entries, 1, egui::Key::ArrowRight), Some(4));
    }

    #[test]
    fn follow_tracks_edit_revision_without_fighting_manual_scroll() {
        let mut state = FollowCurrent {
            key: DocumentKey::new(WindowSessionId::new(1), 0, 4),
            sequence: 2,
            position: Position { row: 2, lane: 0 },
            viewport_size: Vec2::new(120.0, 80.0),
            frame: 8,
        };
        let previous = state;
        state.frame += 1;
        // Scrolling changes the clip origin, which isn't part of follow state.
        assert!(!state.needs_scroll(Some(previous)));
        state.key = state.key.after_edit();
        assert!(state.needs_scroll(Some(previous)));
        assert!(
            FollowCurrent {
                frame: 11,
                ..previous
            }
            .needs_scroll(Some(previous))
        );
        assert!(
            FollowCurrent {
                viewport_size: Vec2::new(120.0, 50.0),
                ..previous
            }
            .needs_scroll(Some(previous))
        );
    }

    #[test]
    fn current_node_is_revealed_beyond_the_scroll_viewport_as_edits_arrive() {
        let document = DocumentSession::new(WindowSessionId::new(1), "", DocumentKind::Text);
        let mut harness = Harness::builder()
            .with_size(Vec2::new(180.0, 154.0))
            .build_ui_state(
                |ui, state: &mut (DocumentSession, f32, Rect)| {
                    let scroll = egui::ScrollArea::both()
                        .max_height(82.0)
                        .min_scrolled_height(0.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            show(
                                ui,
                                Some(super::super::History {
                                    document: &state.0,
                                    comparison: None,
                                }),
                            )
                        });
                    state.1 = scroll.state.offset.y;
                    state.2 = scroll.inner_rect;
                },
                (document, 0.0, Rect::NOTHING),
            );
        for index in 0..12 {
            harness
                .state_mut()
                .0
                .edit(Default::default(), |source| source.push('a'));
            harness.run();
            let (_, offset, viewport) = *harness.state();
            let rect = Position {
                row: index + 1,
                lane: 0,
            }
            .hit_rect(viewport.min - Vec2::new(0.0, offset));
            assert!(
                viewport.contains_rect(rect),
                "node {index} outside {viewport:?}: {rect:?}"
            );
        }
        assert!(harness.state().1 > 0.0);
    }
}
