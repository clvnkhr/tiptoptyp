//! Compiler-assigned numbers painted in source layout space without adding text.
use super::{EditorApp, editor_layout::CursorIndex, source_editor_id, visible_row_indices};
use crate::{
    compiler::ArtifactKey, document::DocumentKey, project_index::TexLabelDefinition,
    settings::TexNumberHintPlacement, tex::labels::MathtoolsOptions, theme,
};
use eframe::egui::{
    self, Color32, FontId, Galley, Pos2, Rect,
    text::{ByteIndex, LayoutJob, LayoutSection},
};
use std::{collections::HashMap, sync::Arc};

struct Hint {
    end: usize,
    byte_end: usize,
    text: Arc<Galley>,
}

impl Hint {
    fn width(&self) -> f32 {
        self.text.size().x + 2.0 * theme::SPACE.content
    }
}

pub(super) struct InlineHints {
    document: DocumentKey,
    artifact: ArtifactKey,
    definitions: Arc<HashMap<String, TexLabelDefinition>>,
    mathtools: MathtoolsOptions,
    source: Arc<str>,
    font: FontId,
    color: Color32,
    pixels_per_point: f32,
    hints: Vec<Hint>,
}

impl EditorApp {
    pub(super) fn tex_reference_index_is_current(&self) -> bool {
        self.preview_document_kind() == crate::document::DocumentKind::Tex
            && !self.project_index_deadline.is_pending()
            && !self.project_index_job.is_running()
            && self.activity.index_error.is_none()
            && (self.current_is_preview_document()
                || self.document().path().as_ref().is_some_and(|path| {
                    self.project_index.subfiles.contains(path)
                        || self
                            .current_tex_build()
                            .is_some_and(|build| build.entry == *path)
                }))
    }

    pub(super) fn prepare_tex_number_hints(&mut self, ui: &egui::Ui) -> Option<Arc<InlineHints>> {
        if self.settings.tex_number_hint_placement != TexNumberHintPlacement::Inline
            || self.document().kind() != crate::document::DocumentKind::Tex
            || !self.tex_reference_index_is_current()
        {
            return None;
        }
        let artifact = self.preview.content.artifact_key()?;
        let labels = self
            .preview
            .compiled_tex_labels()
            .filter(|labels| !labels.is_empty())?;
        let document = self.document().key();
        let cache = source_editor_id(ui.ctx()).with("tex-inline-number-hints");
        let font = theme::annotation_font();
        let color = ui.visuals().weak_text_color();
        let pixels_per_point = ui.ctx().pixels_per_point();
        let index = &self.project_index;
        if let Some(cached) = ui
            .ctx()
            .data(|data| data.get_temp::<Arc<InlineHints>>(cache))
            && cached.document == document
            && cached.artifact == artifact
            && Arc::ptr_eq(&cached.definitions, &index.tex_label_definitions)
            && cached.mathtools == index.tex_mathtools
            && cached.font == font
            && cached.color == color
            && cached.pixels_per_point == pixels_per_point
        {
            return (!cached.hints.is_empty()).then_some(cached);
        }
        let source = self.editor_data.source_snapshot();
        let char_count = self.editor_data.source_metrics().char_count;
        let mut number_layouts = HashMap::new();
        let hints = self
            .editor_data
            .tex_number_hint_targets(0..=char_count)
            .filter_map(|target| {
                let number = index.tex_label_number(labels, &target.key)?;
                let text = number_layouts.entry(number).or_insert_with(|| {
                    ui.painter()
                        .layout_no_wrap(number.to_owned(), font.clone(), color)
                });
                Some(Hint {
                    end: target.range.end,
                    byte_end: target.byte_end,
                    text: text.clone(),
                })
            })
            .collect();
        let prepared = Arc::new(InlineHints {
            document,
            artifact,
            definitions: index.tex_label_definitions.clone(),
            mathtools: index.tex_mathtools,
            source,
            font,
            color,
            pixels_per_point,
            hints,
        });
        ui.ctx()
            .data_mut(|data| data.insert_temp(cache, prepared.clone()));
        (!prepared.hints.is_empty()).then_some(prepared)
    }
}

impl InlineHints {
    pub(super) fn reserve(&self, job: &mut LayoutJob) -> bool {
        // TextEdit can lay out newly typed text before its document revision is
        // published. Apply positions only to the source they were built from.
        if self.hints.is_empty() || job.text != self.source.as_ref() {
            return false;
        }
        let wrap_width = job.wrap.max_width;
        reserve_space(
            job,
            self.hints
                .iter()
                .map(|hint| (hint.byte_end, hint.width()))
                .filter(|(_, width)| *width <= wrap_width),
        );
        true
    }

    pub(super) fn keep_wrapped_tails(
        &self,
        context: &egui::Context,
        original: Arc<Galley>,
    ) -> Arc<Galley> {
        if !original.job.wrap.max_width.is_finite() {
            return original;
        }
        type CachedTailLayout = (Arc<Galley>, Arc<Galley>);
        let id = source_editor_id(context).with("tex-inline-number-tail-layout");
        if let Some((input, output)) = context.data(|data| data.get_temp::<CachedTailLayout>(id))
            && Arc::ptr_eq(&original, &input)
        {
            return output;
        }
        let output =
            keep_wrapped_tails(&original, &self.hints).map_or_else(|| original.clone(), Arc::new);
        context.data_mut(|data| data.insert_temp(id, (original, output.clone())));
        output
    }

    pub(super) fn paint(
        &self,
        ui: &egui::Ui,
        output: &egui::text_edit::TextEditOutput,
        cursor: &CursorIndex,
        viewport: Rect,
    ) {
        let painter = ui.painter().with_clip_rect(viewport);
        let origin = output.galley_pos.to_vec2();
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        let mut observed = Vec::new();
        for index in visible_row_indices(
            &output.galley.rows,
            |row| row.rect(),
            viewport.top() - origin.y,
            viewport.bottom() - origin.y,
        ) {
            let row = &output.galley.rows[index];
            let start = cursor.row_start(index);
            let end = start + row.glyphs.len();
            let first = self.hints.partition_point(|hint| hint.end <= start);
            let last = self.hints.partition_point(|hint| hint.end <= end);
            for hint in &self.hints[first..last] {
                if let Some(rect) = hint_rect(row, hint, start, origin, viewport) {
                    painter.rect_filled(rect, theme::RADIUS.chip, ui.visuals().faint_bg_color);
                    painter.galley(
                        rect.center() - hint.text.size() * 0.5,
                        hint.text.clone(),
                        self.color,
                    );
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    observed.push(serde_json::json!({
                        "end": hint.end,
                        "number": crate::desktop_test::fingerprint(&hint.text.job.text),
                        "rect": [rect.left(), rect.top(), rect.width(), rect.height()]
                    }));
                }
            }
        }
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        {
            let frame = ui.ctx().cumulative_frame_nr();
            let id = inspection_id(ui.ctx());
            ui.ctx()
                .data_mut(|data| data.insert_temp(id, (frame, observed)));
        }
    }

    pub(super) fn visible_at(
        &self,
        end: usize,
        output: &egui::text_edit::TextEditOutput,
        cursor: &CursorIndex,
        viewport: Rect,
    ) -> bool {
        let Some(last) = end.checked_sub(1) else {
            return false;
        };
        let Ok(index) = self.hints.binary_search_by_key(&end, |hint| hint.end) else {
            return false;
        };
        let layout = cursor.layout(&output.galley, egui::text::CCursor::new(last));
        output.galley.rows.get(layout.row).is_some_and(|row| {
            hint_rect(
                row,
                &self.hints[index],
                cursor.row_start(layout.row),
                output.galley_pos.to_vec2(),
                viewport,
            )
            .is_some()
        })
    }
}

fn reserve_space(job: &mut LayoutJob, gaps: impl Iterator<Item = (usize, f32)>) {
    let mut gaps = gaps.peekable();
    if gaps.peek().is_none() {
        return;
    }
    let sections = std::mem::take(&mut job.sections);
    job.sections.reserve(sections.len());
    for mut section in sections {
        while let Some(&(position, width)) = gaps.peek() {
            let at = ByteIndex(position);
            if at >= section.byte_range.end {
                break;
            }
            gaps.next();
            if at > section.byte_range.start {
                let mut prefix = section.clone();
                prefix.byte_range.end = at;
                job.sections.push(prefix);
                section.byte_range.start = at;
                section.leading_space = 0.0;
            }
            section.leading_space += width;
        }
        job.sections.push(section);
    }
    if let Some((end, width)) = gaps.next()
        && let Some(last) = job.sections.last()
        && end == job.text.len()
    {
        job.sections.push(LayoutSection {
            byte_range: ByteIndex(end)..ByteIndex(end),
            leading_space: width,
            format: last.format.clone(),
        });
    }
}

fn keep_wrapped_tails(original: &Galley, hints: &[Hint]) -> Option<Galley> {
    // egui's wrapping path can consume space before a wrapped glyph and
    // discard empty space at the end of a paragraph. Restore the reservation
    // when the badge still fits on the brace's row. Diagnostics and horizontal
    // hit testing then see the same right edge as the painted badge.
    let mut adjusted = None;
    let mut end = 0;
    let mut hints = hints.iter().peekable();
    for (index, row) in original.rows.iter().enumerate() {
        end += row.glyphs.len();
        while hints.peek().is_some_and(|hint| hint.end < end) {
            hints.next();
        }
        if let Some(hint) = hints.next_if(|hint| hint.end == end)
            && let Some(brace) = row.glyphs.last().filter(|glyph| glyph.chr == '}')
        {
            let width = brace.max_x() + hint.width();
            if width > row.size.x && row.pos.x + width <= original.job.wrap.max_width {
                let galley = adjusted.get_or_insert_with(|| original.clone());
                Arc::make_mut(&mut galley.rows[index].row).size.x = width;
                galley.rect.max.x = galley.rect.max.x.max(row.pos.x + width);
            }
        }
        end += usize::from(row.ends_with_newline);
        if hints.peek().is_none() {
            break;
        }
    }
    adjusted
}

fn hint_rect(
    row: &egui::epaint::text::PlacedRow,
    hint: &Hint,
    start: usize,
    origin: egui::Vec2,
    viewport: Rect,
) -> Option<Rect> {
    let next = hint.end.checked_sub(start)?;
    let brace = row.glyphs.get(next.checked_sub(1)?)?;
    if brace.chr != '}' || row.size.y <= 0.0 {
        return None;
    }
    let left = row.pos.x + brace.max_x();
    let right = row.pos.x + row.x_offset(egui::text::CharIndex(next));
    let rect = Rect::from_min_size(
        Pos2::new(
            left + theme::SPACE.small,
            row.rect().center().y - hint.text.size().y / 2.0,
        ) + origin,
        hint.text.size() + egui::vec2(2.0 * theme::SPACE.small, 0.0),
    );
    // A wrap can consume the gap or put the closing brace at the right edge.
    // In that case the number is available in the same hover as the source.
    (rect.right() <= right + origin.x && viewport.contains_rect(rect)).then_some(rect)
}

#[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
fn inspection_id(context: &egui::Context) -> egui::Id {
    source_editor_id(context).with("tex-inline-number-inspection")
}

#[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
pub(super) fn inspection(context: &egui::Context) -> Vec<serde_json::Value> {
    let frame = context.cumulative_frame_nr();
    let id = inspection_id(context);
    context
        .data(|data| data.get_temp::<(u64, Vec<serde_json::Value>)>(id))
        .filter(|(painted, _)| frame.saturating_sub(*painted) <= 1)
        .map_or_else(Vec::new, |(_, hints)| hints)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::text::TextFormat;

    #[test]
    fn number_space_preserves_tex_source_and_accepts_end_of_line_and_file() {
        let source = "α \\eqref{eq:a}. \\ref{eq:a}\n\\label{eq:a}";
        let endpoints: Vec<_> = source
            .match_indices('}')
            .map(|(byte, _)| byte + 1)
            .collect();
        let context = egui::Context::default();
        context
            .run_ui(Default::default(), |ui| {
                let job = LayoutJob::simple(
                    source.to_owned(),
                    FontId::monospace(14.0),
                    Color32::WHITE,
                    f32::INFINITY,
                );
                let plain = ui.fonts_mut(|fonts| fonts.layout_job(job.clone()));
                let mut spaced = job;
                reserve_space(&mut spaced, endpoints.iter().map(|&byte| (byte, 35.0)));
                let spaced = ui.fonts_mut(|fonts| fonts.layout_job(spaced));
                assert_eq!(spaced.job.text, source);
                assert_eq!(spaced.rows.len(), plain.rows.len());
                let cursor = CursorIndex::new(&spaced);
                for byte in &endpoints {
                    let end = source[..*byte].chars().count();
                    let layout = cursor.layout(&spaced, egui::text::CCursor::new(end - 1));
                    let row = &spaced.rows[layout.row];
                    assert_eq!(row.glyphs[layout.column.0].chr, '}');
                    let gap = row.x_offset(egui::text::CharIndex(layout.column.0 + 1))
                        - row.glyphs[layout.column.0].max_x();
                    assert!(
                        gap >= 34.0,
                        "badge needs its reserved width at {byte}, got {gap}"
                    );
                }
                assert_eq!(spaced.rows[0].text(), "α \\eqref{eq:a}. \\ref{eq:a}");
            })
            .drop_without_applying_deltas();
    }

    #[test]
    fn section_splits_keep_the_original_style_and_add_space_at_a_section_boundary() {
        let mut job = LayoutJob::default();
        let first = TextFormat::simple(FontId::monospace(14.0), Color32::RED);
        let second = TextFormat::simple(FontId::monospace(14.0), Color32::BLUE);
        job.append("{a}", 2.0, first.clone());
        job.append(" xyz", 3.0, second.clone());
        reserve_space(&mut job, [(2, 20.0), (3, 30.0)].into_iter());
        assert_eq!(job.text, "{a} xyz");
        assert_eq!(
            job.sections
                .iter()
                .map(|section| section.leading_space)
                .collect::<Vec<_>>(),
            [2.0, 20.0, 33.0]
        );
        assert_eq!(
            job.sections
                .iter()
                .map(|section| &section.format)
                .collect::<Vec<_>>(),
            [&first, &first, &second]
        );
    }

    #[test]
    fn wrapped_tail_keeps_a_number_when_it_fits_beside_the_source() {
        let source = format!("{}\n", "word ".repeat(40) + r"\ref{a}");
        let end = source.len() - 1;
        let context = egui::Context::default();
        context
            .run_ui(Default::default(), |ui| {
                let text = ui.painter().layout_no_wrap(
                    "1.1".to_owned(),
                    FontId::monospace(10.0),
                    Color32::WHITE,
                );
                let hint = Hint {
                    end,
                    byte_end: end,
                    text,
                };
                let mut job = LayoutJob::simple(
                    source.clone(),
                    FontId::monospace(14.0),
                    Color32::WHITE,
                    180.0,
                );
                reserve_space(&mut job, [(hint.byte_end, hint.width())].into_iter());
                let original = ui.fonts_mut(|fonts| fonts.layout_job(job));
                assert!(original.rows.len() > 2);
                let adjusted = keep_wrapped_tails(&original, std::slice::from_ref(&hint))
                    .expect("the final short wrapped row has room for the number");
                assert_eq!(adjusted.job.text, source);
                let cursor = CursorIndex::new(&adjusted);
                let layout = cursor.layout(&adjusted, egui::text::CCursor::new(end - 1));
                let row = &adjusted.rows[layout.row];
                let viewport =
                    Rect::from_min_size(Pos2::ZERO, egui::vec2(180.0, adjusted.size().y));
                let start = cursor.row_start(layout.row);
                let rect = hint_rect(row, &hint, start, egui::Vec2::ZERO, viewport).unwrap();
                assert!(rect.right() <= row.rect().right());
                let narrow = viewport.with_max_x(rect.right() - 1.0);
                assert!(hint_rect(row, &hint, start, egui::Vec2::ZERO, narrow).is_none());
            })
            .drop_without_applying_deltas();
    }
}
