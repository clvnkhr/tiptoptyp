//! Revision-owned TeX hints in source layout space without inserting source text.
use super::{EditorApp, editor_layout::CursorIndex, source_editor_id, visible_row_indices};
use crate::{
    compiler::ArtifactKey,
    document::DocumentKey,
    project_index::TexLabelDefinition,
    settings::{TexInlineHintSettings, TexNumberHintPlacement},
    theme,
};
use eframe::egui::{
    self, Color32, FontId, Galley, Pos2, Rect,
    text::{ByteIndex, LayoutJob, LayoutSection},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

struct Hint {
    end: usize,
    byte_end: usize,
    text: Arc<Galley>,
    number: Option<String>,
    detail: Option<Detail>,
}

struct Detail {
    kind: DetailKind,
    text: String,
}

enum DetailKind {
    Citation,
    LabelCount { key: Arc<str>, count: usize },
    Path,
}

#[derive(Default)]
struct Draft {
    end: usize,
    number: Option<String>,
    detail: Option<Detail>,
}

impl Draft {
    fn text(&self) -> String {
        match (&self.number, &self.detail) {
            (Some(number), Some(detail)) => format!("{number} · {}", detail.text),
            (Some(number), None) => number.clone(),
            (None, Some(detail)) => detail.text.clone(),
            (None, None) => unreachable!("a hint requires some content"),
        }
    }
}

impl Hint {
    fn width(&self) -> f32 {
        self.text.size().x + 2.0 * theme::SPACE.content
    }
}

pub(super) struct InlineHints {
    document: DocumentKey,
    artifact: Option<ArtifactKey>,
    // Each accepted TeX project index builds a fresh definitions Arc, even
    // when it has no labels. This identifies the full index used by the hints.
    index_identity: Arc<HashMap<String, TexLabelDefinition>>,
    settings: TexInlineHintSettings,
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

    pub(super) fn prepare_tex_inline_hints(&mut self, ui: &egui::Ui) -> Option<Arc<InlineHints>> {
        if self.document().kind() != crate::document::DocumentKind::Tex
            || !self.tex_reference_index_is_current()
        {
            return None;
        }
        let settings = self.settings.tex_inline_hints;
        let labels = (self.settings.tex_number_hint_placement == TexNumberHintPlacement::Inline)
            .then(|| self.preview.compiled_tex_labels())
            .flatten()
            .filter(|labels| !labels.is_empty());
        let artifact = labels.and_then(|_| self.preview.content.artifact_key());
        if artifact.is_none()
            && !settings.citation_summaries
            && !settings.label_counts
            && !settings.resolved_paths
        {
            return None;
        }
        let document = self.document().key();
        let cache = source_editor_id(ui.ctx()).with("tex-inline-hints");
        let font = theme::annotation_font();
        let color = ui.visuals().weak_text_color();
        let pixels_per_point = ui.ctx().pixels_per_point();
        let index = &self.project_index;
        if let Some(cached) = ui
            .ctx()
            .data(|data| data.get_temp::<Arc<InlineHints>>(cache))
            && cached.document == document
            && cached.artifact == artifact
            && Arc::ptr_eq(&cached.index_identity, &index.tex_label_definitions)
            && cached.settings == settings
            && cached.font == font
            && cached.color == color
            && cached.pixels_per_point == pixels_per_point
        {
            return (!cached.hints.is_empty()).then_some(cached);
        }
        let source = self.editor_data.source_snapshot();
        let indexed_paths = self
            .tabs
            .current_record()
            .document
            .path()
            .as_ref()
            .and_then(|path| index.tex_resolved_path_hints.get(path));
        let drafts = collect_hints(
            &mut self.editor_data,
            index,
            labels.filter(|_| artifact.is_some()),
            indexed_paths
                .map(|paths| paths.for_source(&source))
                .unwrap_or_default(),
            settings,
        );
        let mut layouts = HashMap::new();
        let hints = drafts
            .into_iter()
            .map(|(byte_end, draft)| {
                let display = draft.text();
                let text = layouts
                    .entry(display.clone())
                    .or_insert_with(|| ui.painter().layout_no_wrap(display, font.clone(), color))
                    .clone();
                Hint {
                    end: draft.end,
                    byte_end,
                    text,
                    number: draft.number,
                    detail: draft.detail,
                }
            })
            .collect();
        let prepared = Arc::new(InlineHints {
            document,
            artifact,
            index_identity: index.tex_label_definitions.clone(),
            settings,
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

fn collect_hints(
    data: &mut crate::editor_data::EditorDerivedData,
    index: &crate::project_index::ProjectIndex,
    labels: Option<&crate::tex::labels::CompiledLabels>,
    paths: &[crate::project_index::TexPathHint],
    settings: TexInlineHintSettings,
) -> BTreeMap<usize, Draft> {
    let mut hints = BTreeMap::new();
    let counts = settings.label_counts && index.warning().is_none();
    let char_count = data.source_metrics().char_count;
    if labels.is_some() || counts {
        for target in data.tex_number_hint_targets(0..=char_count) {
            let number = labels.and_then(|labels| index.tex_label_number(labels, &target.key));
            let detail = (counts
                && target.kind == crate::editor_features::tex_targets::ReferenceKind::Label
                && matches!(
                    index.tex_label_definitions.get(target.key.as_ref()),
                    Some(TexLabelDefinition::Unique(_))
                ))
            .then(|| {
                let count = index.reference_indexes_for_label(&target.key).len();
                Detail {
                    text: if count == 1 {
                        "1 ref".into()
                    } else {
                        format!("{count} refs")
                    },
                    kind: DetailKind::LabelCount {
                        key: target.key,
                        count,
                    },
                }
            });
            if number.is_some() || detail.is_some() {
                hints.insert(
                    target.byte_end,
                    Draft {
                        end: target.range.end,
                        number: number.map(str::to_owned),
                        detail,
                    },
                );
            }
        }
    }
    if settings.citation_summaries && !index.tex_citation_summaries.is_empty() {
        for target in data.tex_citation_hint_targets() {
            if let Some(text) = citation_summary(target.keys, &index.tex_citation_summaries) {
                hints.insert(
                    target.byte_end,
                    Draft {
                        end: target.end,
                        number: None,
                        detail: Some(Detail {
                            kind: DetailKind::Citation,
                            text,
                        }),
                    },
                );
            }
        }
    }
    if settings.resolved_paths {
        for hint in paths {
            hints.insert(
                hint.byte_end,
                Draft {
                    end: data.byte_to_char(hint.byte_end),
                    number: None,
                    detail: Some(Detail {
                        kind: DetailKind::Path,
                        text: hint.text.to_string(),
                    }),
                },
            );
        }
    }
    hints
}

fn citation_summary(keys: &[String], bibliography: &HashMap<String, Arc<str>>) -> Option<String> {
    let mut seen = HashSet::new();
    let mut resolved = keys
        .iter()
        .filter(|key| seen.insert(key.as_str()))
        .filter_map(|key| bibliography.get(key));
    let mut result = resolved.next()?.to_string();
    if let Some(second) = resolved.next() {
        result.push_str(" · ");
        result.push_str(second);
        let remaining = resolved.count();
        if remaining > 0 {
            result.push_str(&format!(" · +{remaining}"));
        }
    }
    Some(result)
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
        let id = source_editor_id(context).with("tex-inline-hint-tail-layout");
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
    ) -> Option<Arc<str>> {
        let painter = ui.painter().with_clip_rect(viewport);
        let origin = output.galley_pos.to_vec2();
        let mut selected_label = None;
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
                    let mut background = ui.visuals().faint_bg_color;
                    if let Some(Detail {
                        kind: DetailKind::LabelCount { key, count },
                        text,
                    }) = &hint.detail
                        && *count > 0
                    {
                        let response = ui.interact(
                            rect,
                            output.response.id.with((
                                "tex-label-count",
                                self.document.owner,
                                self.document.epoch,
                                self.document.revision,
                                hint.end,
                            )),
                            egui::Sense::click(),
                        );
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                true,
                                format!("{text} to {key}"),
                            )
                        });
                        if response.hovered() || response.has_focus() {
                            background = ui.visuals().widgets.hovered.weak_bg_fill;
                        }
                        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                        crate::desktop_test::observe(
                            &format!("editor.tex_label_refs.{}", hint.end),
                            &response,
                        );
                        if response.clicked() {
                            selected_label = Some(key.clone());
                        }
                        response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("Show label references");
                    }
                    painter.rect_filled(rect, theme::RADIUS.chip, background);
                    painter.galley(
                        rect.center() - hint.text.size() * 0.5,
                        hint.text.clone(),
                        self.color,
                    );
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    observed.push(serde_json::json!({
                        "end": hint.end,
                        "number": hint.number.as_deref().map(crate::desktop_test::fingerprint),
                        "detail": hint.detail.as_ref().map(|detail| serde_json::json!({
                            "kind": match detail.kind {
                                DetailKind::Citation => "citation",
                                DetailKind::LabelCount { .. } => "label_count",
                                DetailKind::Path => "path",
                            },
                            "text": crate::desktop_test::fingerprint(&detail.text),
                        })),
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
        selected_label
    }

    pub(super) fn number_visible_at(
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
        if self.hints[index].number.is_none() {
            return false;
        }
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
    // when the badge still fits on the target's row. Diagnostics and horizontal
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
            && let Some(last) = row.glyphs.last()
        {
            let width = last.max_x() + hint.width();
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
    let last = row.glyphs.get(next.checked_sub(1)?)?;
    if row.size.y <= 0.0 {
        return None;
    }
    let left = row.pos.x + last.max_x();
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
    source_editor_id(context).with("tex-inline-hint-inspection")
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
    fn project_hints_resolve_without_a_pdf_and_keep_exact_source_anchors() {
        use crate::document::{DocumentKind, DocumentSnapshot};
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let main = root.join("paper.tex");
        let source = concat!(
            "\\addbibresource{refs.bib}\n",
            "α \\label{sec:Main} \\label{dup} \\label{dup}\n",
            "\\ref{sec:Main} \\ref{sec:main} \\ref{@sec:Main} \\cite{evans,missing,evans}\n",
            "\\input{proof}\n\\input proof"
        );
        std::fs::write(&main, source).unwrap();
        std::fs::write(root.join("proof.tex"), "\\eqref{sec:Main}").unwrap();
        std::fs::write(
            root.join("refs.bib"),
            "@book{evans, author = {Evans, Lawrence C.}, year = {2010}, title = {PDE}}",
        )
        .unwrap();
        let index = crate::project_index::analyze_project(&root, &main, &BTreeMap::new());
        let paths = index.tex_resolved_path_hints[&main].for_source(source);
        let mut data = crate::editor_data::EditorDerivedData::default();
        data.set_document_kind(DocumentKind::Tex);
        let key = DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(1), 0, 0);
        data.prepare_source(&DocumentSnapshot::fixture(key, source));
        let settings = TexInlineHintSettings::default();
        let hints = collect_hints(&mut data, &index, None, paths, settings);
        let anchor = |token: &str| source.find(token).unwrap() + token.len();
        assert_eq!(hints[&anchor(r"\label{sec:Main}")].text(), "2 refs");
        assert_eq!(
            hints[&anchor(r"\cite{evans,missing,evans}")].text(),
            "Evans, 2010"
        );
        assert_eq!(hints[&anchor(r"\input{proof}")].text(), "proof.tex");
        assert_eq!(hints[&anchor(r"\input proof")].text(), "proof.tex");
        assert!(!hints.contains_key(&anchor(r"\label{dup}")));
        for (&byte, hint) in &hints {
            assert_eq!(hint.end, source[..byte].chars().count());
        }
        let disabled = TexInlineHintSettings {
            citation_summaries: false,
            label_counts: false,
            resolved_paths: false,
        };
        assert!(collect_hints(&mut data, &index, None, paths, disabled).is_empty());
    }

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
    fn wrapped_tail_keeps_a_path_beside_a_bare_input() {
        let source = format!("{}\n", "word ".repeat(40) + r"\input proof");
        let end = source.len() - 1;
        let context = egui::Context::default();
        context
            .run_ui(Default::default(), |ui| {
                let text = ui.painter().layout_no_wrap(
                    "proof.tex".to_owned(),
                    FontId::monospace(10.0),
                    Color32::WHITE,
                );
                let hint = Hint {
                    end,
                    byte_end: end,
                    text,
                    number: None,
                    detail: Some(Detail {
                        kind: DetailKind::Path,
                        text: "proof.tex".into(),
                    }),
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
                    .expect("the final short wrapped row has room for the path");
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
