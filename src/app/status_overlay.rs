use std::collections::VecDeque;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, LayerId, Order, Painter, Pos2, Rect, epaint::TextShape};

use super::{Notice, StatusLogEntry, notice_color, viewport_scoped_id};
use crate::{settings::FloatingStatus, theme};

const MAX_MESSAGE_CHARS: usize = 512;
const FADE_FRAME: Duration = Duration::from_millis(32);
const OUTLINE_RADIUS: f32 = 2.0;

/// The exact available width, font, and displayed notice of the status message.
pub(super) struct Lane {
    pub(super) rect: Rect,
    pub(super) font: egui::FontId,
    pub(super) shown: Option<Notice>,
}

impl Lane {
    pub(super) fn from_status_bar(ui: &egui::Ui) -> Self {
        let mut font = egui::FontSelection::Default.resolve(ui.style());
        font.size = theme::TYPE.supporting;
        Self {
            rect: ui.available_rect_before_wrap(),
            font,
            shown: None,
        }
    }
}

/// Owns the frozen presentation clock while the pointer is over recent status.
#[derive(Default)]
pub(super) struct Overlay {
    held_since: Option<Instant>,
    dismiss_row: Option<usize>,
}

impl Overlay {
    pub(super) fn show(
        &mut self,
        context: &egui::Context,
        lane: &Lane,
        bounds: Rect,
        entries: &mut VecDeque<StatusLogEntry>,
        now: Instant,
        options: FloatingStatus,
    ) -> (usize, Option<Rect>) {
        let rise = f32::from(options.rise_px);
        let at = self.held_since.unwrap_or(now);
        let shown = lane.shown.as_ref().and_then(|notice| {
            entries
                .iter()
                .position(|entry| entry.detail == notice.message && entry.kind == notice.kind)
        });
        let recent = entries
            .iter()
            .enumerate()
            .filter(|(index, _)| Some(*index) != shown)
            .filter_map(|(index, entry)| {
                Some((
                    index,
                    entry,
                    Age::visible_at(entry.overlay_since?, at, options)?,
                ))
            })
            .take(usize::from(options.max_lines))
            .collect::<Vec<_>>();
        let clip = Rect::from_x_y_ranges(lane.rect.x_range(), bounds.y_range()).intersect(bounds);
        if recent.is_empty() || !clip.is_positive() || clip.height() < lane.font.size {
            self.release_hold(entries, now, options);
            return (0, None);
        }

        // A painter layer alone has no hit-test area. Clicking, dragging,
        // and hovering the UI underneath continue to work.
        let painter = context
            .layer_painter(LayerId::new(
                Order::Middle,
                viewport_scoped_id(context, "floating-status-history"),
            ))
            .with_clip_rect(
                clip.expand2(egui::vec2(OUTLINE_RADIUS, 0.0))
                    .intersect(bounds),
            );
        let mut next_bottom = clip.bottom() - theme::SPACE.small;
        let mut newest_rect = None;
        let mut hover_area = Rect::NOTHING;
        let close_width = 19.0;
        let mut placed = Vec::with_capacity(recent.len());
        for (index, entry, age) in recent {
            let color = notice_color(entry.kind, context);
            let mut job = egui::text::LayoutJob::simple(
                entry
                    .detail
                    .chars()
                    .chain(
                        entry
                            .input
                            .iter()
                            .flat_map(|trigger| "  ·  ".chars().chain(trigger.chars())),
                    )
                    .take(MAX_MESSAGE_CHARS)
                    .collect(),
                lane.font.clone(),
                Color32::PLACEHOLDER,
                lane.rect.width(),
            );
            job.wrap.max_rows = 1;
            job.wrap.break_anywhere = true;
            let galley = painter.layout_job(job);
            let pos = egui::pos2(
                lane.rect.left(),
                next_bottom - galley.size().y - rise * age.fade_fraction(),
            );
            let row_rect = Rect::from_min_size(pos, egui::vec2(lane.rect.width(), galley.size().y));
            if row_rect.top() < clip.top() {
                break;
            }

            hover_area = hover_area.union(Rect::from_min_max(
                pos - egui::vec2(
                    close_width,
                    if self.held_since.is_some() { rise } else { 0.0 },
                ),
                pos + galley.size() + egui::vec2(0.0, rise),
            ));
            next_bottom -= galley.size().y + theme::SPACE.small;
            placed.push((index, galley, pos, color, age));
        }

        // The gutter is also used by Explorer tree nodes. Arm a dismiss
        // button only from its own text. The pointer can then move left to it
        // without turning the rest of the gutter into invisible controls.
        let pointer = context.input(|input| input.pointer.hover_pos().filter(|_| input.focused));
        let hovered = pointer.is_some_and(|point| {
            hover_area
                .expand(theme::SPACE.small)
                .intersect(bounds)
                .contains(point)
                && (point.x >= lane.rect.left() || self.dismiss_row.is_some())
        });
        if hovered {
            self.held_since = Some(now);
            self.dismiss_row = pointer.and_then(|point| {
                placed.iter().find_map(|(index, galley, pos, _, age)| {
                    let mut row = Rect::from_min_size(*pos, galley.size());
                    if self.dismiss_row == Some(*index) {
                        row.min.x -= close_width;
                        row.max.y += rise * age.fade_fraction();
                    }
                    row = row.expand2(egui::vec2(0., theme::SPACE.small * 0.5));
                    row.contains(point).then_some(*index)
                })
            });
        } else {
            self.release_hold(entries, now, options);
        }

        let painted = placed.len();
        let mut dismiss_all = false;
        for (index, galley, mut pos, color, age) in placed {
            if hovered {
                entries[index].overlay_since = Some(now);
                pos.y += rise * age.fade_fraction();
            }
            if self.dismiss_row == Some(index) {
                let side = close_width.min(galley.size().y + theme::SPACE.small);
                let left = (lane.rect.left() - close_width).max(bounds.left());
                let button =
                    egui::Area::new(viewport_scoped_id(context, "dismiss-status-row").with(index))
                        .fixed_pos(egui::pos2(left, pos.y + (galley.size().y - side) * 0.5))
                        .order(Order::Foreground)
                        .movable(false)
                        .fade_in(false)
                        .constrain(false)
                        .show(context, |ui| {
                            ui.spacing_mut().interact_size = egui::vec2(side, side);
                            ui.add_sized([side, side], egui::Button::new("×").frame(false))
                                .on_hover_text("Dismiss all floating messages")
                        });
                dismiss_all |= button.inner.clicked();
            }
            newest_rect.get_or_insert(
                Rect::from_min_size(pos, egui::vec2(lane.rect.width(), galley.size().y))
                    .intersect(clip),
            );
            let opacity = age.opacity(hovered);
            outline_text(&painter, pos, galley, color, opacity);
            if !hovered {
                context.request_repaint_after(age.next_frame());
            }
        }
        if dismiss_all {
            // Retire hidden overflow too, or it would fill the newly freed
            // rows. The current status and full log remain accessible.
            for (index, entry) in entries.iter_mut().enumerate() {
                if Some(index) != shown {
                    entry.overlay_since = None;
                }
            }
            *self = Self::default();
            context.request_repaint();
            return (0, None);
        }
        (painted, newest_rect)
    }

    pub(super) fn release_hold(
        &mut self,
        entries: &mut VecDeque<StatusLogEntry>,
        now: Instant,
        options: FloatingStatus,
    ) {
        self.dismiss_row = None;
        if let Some(paused_at) = self.held_since.take() {
            for since in entries
                .iter_mut()
                .filter_map(|entry| entry.overlay_since.as_mut())
            {
                if Age::visible_at(*since, paused_at, options).is_some() {
                    // Messages arriving during hover enter at the configured opacity.
                    *since = now;
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Age {
    elapsed: Duration,
    hold: Duration,
    fade: Duration,
    maximum: f32,
}

impl Age {
    fn visible_at(since: Instant, at: Instant, options: FloatingStatus) -> Option<Self> {
        let elapsed = at.saturating_duration_since(since);
        let hold = Duration::from_secs(options.hold_seconds.into());
        let fade = Duration::from_secs(options.fade_seconds.into());
        (elapsed < hold + fade).then_some(Self {
            elapsed,
            hold,
            fade,
            maximum: f32::from(options.max_opacity_percent) / 100.0,
        })
    }

    fn fade_fraction(self) -> f32 {
        self.elapsed.saturating_sub(self.hold).as_secs_f32() / self.fade.as_secs_f32()
    }

    fn opacity(self, hovered: bool) -> f32 {
        if hovered {
            self.maximum
        } else {
            self.maximum * (1.0 - self.fade_fraction())
        }
    }

    fn next_frame(self) -> Duration {
        if self.elapsed < self.hold {
            self.hold - self.elapsed
        } else {
            (self.hold + self.fade - self.elapsed).min(FADE_FRAME)
        }
    }
}
// Sixteen shifted copies form the outline. Giving each one the requested
// alpha makes overlaps effectively opaque, even at a low setting. Share the
// alpha across passes so even a fully overlapping outline respects the cap.
fn outline_opacity(opacity: f32) -> f32 {
    1.0 - (1.0 - opacity).powf(1.0 / 16.0)
}

fn outline_text(
    painter: &Painter,
    pos: Pos2,
    galley: std::sync::Arc<egui::Galley>,
    color: Color32,
    opacity: f32,
) {
    let luminance =
        u32::from(color.r()) * 54 + u32::from(color.g()) * 183 + u32::from(color.b()) * 19;
    let outline = if luminance > 128 * 256 {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    let text = TextShape::new(pos, galley, color).with_opacity_factor(opacity);
    let stroke = text
        .clone()
        .with_override_text_color(outline)
        .with_opacity_factor(outline_opacity(opacity));
    let diagonal = std::f32::consts::FRAC_1_SQRT_2;
    for radius in [1.0, OUTLINE_RADIUS] {
        for (x, y) in [
            (1.0, 0.0),
            (diagonal, diagonal),
            (0.0, 1.0),
            (-diagonal, diagonal),
            (-1.0, 0.0),
            (-diagonal, -diagonal),
            (0.0, -1.0),
            (diagonal, -diagonal),
        ] {
            let mut edge = stroke.clone();
            edge.pos += radius * egui::vec2(x, y);
            painter.add(edge);
        }
    }
    painter.add(text);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(since: Instant) -> StatusLogEntry {
        StatusLogEntry {
            input: None,
            timestamp: String::new(),
            detail: String::new(),
            kind: super::super::NoticeKind::Info,
            overlay_since: Some(since),
        }
    }

    #[test]
    fn stacked_outline_passes_fade_with_the_glyphs() {
        for opacity in [0., 0.1, 0.5, 0.8, 1.] {
            let combined = 1.0 - (1.0 - outline_opacity(opacity)).powi(16);
            assert!((combined - opacity).abs() < 0.00001);
        }
    }

    #[test]
    fn status_fade_sleeps_until_needed_then_ends_at_the_deadline() {
        let since = Instant::now();
        let options = FloatingStatus::default();
        let first = Age::visible_at(since, since, options).unwrap();
        assert_eq!(first.next_frame(), Duration::from_secs(3));
        assert_eq!(first.opacity(false), 0.9);
        let fading = Age::visible_at(since, since + Duration::from_millis(4500), options).unwrap();
        assert_eq!(fading.next_frame(), FADE_FRAME);
        assert_eq!(fading.opacity(false), 0.45);
        assert_eq!(fading.opacity(true), 0.9);
        assert!(Age::visible_at(since, since + Duration::from_secs(6), options).is_none());
        let custom = FloatingStatus {
            hold_seconds: 0,
            fade_seconds: 2,
            max_opacity_percent: 50,
            ..options
        };
        let mid = Age::visible_at(since, since + Duration::from_secs(1), custom).unwrap();
        assert_eq!(mid.opacity(false), 0.25);
        assert!(Age::visible_at(since, since + Duration::from_secs(2), custom).is_none());
    }

    #[test]
    fn status_stack_matches_the_bar_and_keeps_the_underlying_button_clickable() {
        use egui_kittest::{Harness, kittest::Queryable as _};

        let now = Instant::now();
        let message_width = 200.0;
        let mut newest = entry(now);
        newest.detail = "A newer status".into();
        let mut older = entry(now);
        older.detail = "An older status".into();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(320.0, 120.0))
            .build_ui_state(
                |ui, (overlay, entries, clicked)| {
                    let bounds = ui.max_rect();
                    let lane = Lane {
                        rect: Rect::from_min_size(
                            egui::pos2(bounds.left() + 40.0, bounds.bottom()),
                            egui::vec2(message_width, 20.0),
                        ),
                        font: egui::FontId::monospace(12.0),
                        shown: Some(Notice {
                            message: "A newer status".into(),
                            kind: super::super::NoticeKind::Info,
                        }),
                    };
                    let (count, newest) = overlay.show(
                        ui.ctx(),
                        &lane,
                        bounds,
                        entries,
                        now,
                        FloatingStatus::default(),
                    );
                    if entries[1].overlay_since.is_none() {
                        assert_eq!((count, newest), (0, None));
                        return;
                    }
                    assert_eq!(count, 2);
                    let newest = newest.expect("the first floating row is visible");
                    assert_eq!(newest.x_range(), lane.rect.x_range());
                    assert_eq!(newest.bottom(), bounds.bottom() - theme::SPACE.small);
                    let button = Rect::from_min_size(newest.min, egui::vec2(70.0, 16.0));
                    *clicked |= ui.put(button, egui::Button::new("Open")).clicked();
                },
                (
                    Overlay::default(),
                    VecDeque::from([newest.clone(), newest, older]),
                    false,
                ),
            );
        harness.run();
        harness.get_by_label("Open").click();
        harness.run();
        assert!(harness.state().2);

        let rows = harness
            .output()
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text)
                    if text.galley.job.text.ends_with("status")
                        && text.override_text_color.is_none() =>
                {
                    Some(text)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].galley.job.text, "A newer status");
        assert_eq!(rows[1].galley.job.text, "An older status");
        assert!(rows[0].pos.y > rows[1].pos.y);
        let outlined_left_edge = rows[0].pos - egui::vec2(2.0, 0.0);
        assert!(harness.output().shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(text)
                if text.galley.job.text == "A newer status"
                    && text.override_text_color.is_some()
                    && text.pos == outlined_left_edge
                    && shape.clip_rect.contains(text.pos))
        }));
        for row in rows {
            let layout = &row.galley.job;
            assert_eq!(
                layout.sections[0].format.font_id,
                egui::FontId::monospace(12.0)
            );
            assert_eq!(layout.wrap.max_width, message_width);
            assert_eq!(layout.wrap.max_rows, 1);
        }
        // A different row's dismiss button used to steal this click from
        // whatever was underneath, e.g. another branch in Undo History.
        assert_eq!(harness.get_all_by_label("×").count(), 1);
        harness.get_by_label("×").click();
        harness.run();
        assert_eq!(
            harness
                .state()
                .1
                .iter()
                .filter(|entry| entry.overlay_since.is_none())
                .count(),
            2
        );
        assert!(
            harness.state().1[0].overlay_since.is_some(),
            "current status is not dismissible"
        );
    }

    #[test]
    fn floating_rows_stay_below_comparison_markers_without_dismissing_history() {
        let now = Instant::now();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(320., 120.))
            .build_ui_state(
                |ui, (overlay, entries, limited)| {
                    let mut bounds = ui.max_rect();
                    let lane = Lane::from_status_bar(ui);
                    if *limited {
                        // Just enough space for one full row and part of another.
                        let line = ui.fonts_mut(|fonts| fonts.row_height(&lane.font));
                        bounds.min.y = bounds.bottom() - (line + theme::SPACE.small) * 1.5;
                    }
                    let (count, _) = overlay.show(
                        ui.ctx(),
                        &lane,
                        bounds,
                        entries,
                        now,
                        FloatingStatus::default(),
                    );
                    assert_eq!(count, if *limited { 1 } else { 2 });
                },
                (
                    Overlay::default(),
                    VecDeque::from([entry(now), entry(now)]),
                    true,
                ),
            );
        harness.run();
        harness.state_mut().2 = false;
        harness.step();
    }

    #[test]
    fn releasing_hover_resets_live_rows_without_reviving_expired_rows() {
        let since = Instant::now();
        let paused_at = since + Duration::from_secs(6);
        let now = paused_at + Duration::from_secs(30);
        let mut entries = VecDeque::from([
            entry(now - Duration::from_secs(1)),
            entry(since + Duration::from_secs(2)),
            entry(since),
        ]);
        let mut overlay = Overlay {
            held_since: Some(paused_at),
            ..Default::default()
        };
        overlay.release_hold(&mut entries, now, Default::default());
        assert_eq!(entries[0].overlay_since, Some(now));
        assert_eq!(entries[1].overlay_since, Some(now));
        assert_eq!(entries[2].overlay_since, Some(since));
        overlay.release_hold(
            &mut entries,
            now + Duration::from_secs(6),
            Default::default(),
        );
        assert_eq!(entries[0].overlay_since, Some(now));
    }
}
