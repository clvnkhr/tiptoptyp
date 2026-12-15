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
    epaint::text::LayoutHandle,
    text::{ByteIndex, LayoutJob, LayoutSection},
};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap, HashSet},
    ops::Range,
    path::PathBuf,
    sync::Arc,
};

#[derive(Clone)]
struct Hint {
    end: usize,
    byte_start: usize,
    byte_end: usize,
    text: Arc<Galley>,
    number: Option<Arc<str>>,
    detail: Option<Detail>,
}

#[derive(Clone)]
struct Detail {
    kind: DetailKind,
    text: Arc<str>,
}

#[derive(Clone)]
enum DetailKind {
    Citation,
    LabelCount { key: Arc<str>, count: usize },
    Path,
}

#[derive(Default)]
struct Draft {
    end: usize,
    byte_start: usize,
    number: Option<Arc<str>>,
    detail: Option<Detail>,
}

impl Draft {
    fn text(&self) -> String {
        match (&self.number, &self.detail) {
            (Some(number), Some(detail)) => format!("{number} · {}", detail.text),
            (Some(number), None) => number.to_string(),
            (None, Some(detail)) => detail.text.to_string(),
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
    document_path: Option<PathBuf>,
    preview_owner: DocumentKey,
    preview_path: Option<PathBuf>,
    // Missing candidates during a refresh leave these admitted identities
    // untouched. Project details and compiled numbers refresh independently.
    artifact: Option<ArtifactKey>,
    // Each accepted TeX project index builds a fresh definitions Arc, even
    // when it has no labels. This identifies the full index used by the hints.
    index_identity: Option<Arc<HashMap<String, TexLabelDefinition>>>,
    settings: TexInlineHintSettings,
    source: Arc<str>,
    font: FontId,
    color: Color32,
    // All hint meshes are laid out together. Renew one weak handle per frame
    // to check the viewport, font atlas and scale without walking every hint.
    layout_handle: Option<LayoutHandle>,
    hints: Vec<Hint>,
}

type CachedTailLayout = (Arc<Galley>, Arc<Galley>);

pub(super) fn clear_viewport_cache(context: &egui::Context) {
    let editor = source_editor_id(context);
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    let inspection = inspection_id(context);
    context.data_mut(|data| {
        data.remove::<Arc<InlineHints>>(editor.with("tex-inline-hints"));
        data.remove::<CachedTailLayout>(editor.with("tex-inline-hint-tail-layout"));
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        data.remove::<(u64, Vec<serde_json::Value>)>(inspection);
    });
}

impl EditorApp {
    pub(super) fn toggle_reference_panel(&mut self, key: &str, context: &egui::Context) {
        let id = super::source_editor_id(context).with("toggle-reference-panel");
        let frame = context.cumulative_frame_nr();
        // A layout retry can replay the label hint click inside the same frame.
        if context.data_mut(|data| {
            if data.get_temp::<u64>(id) == Some(frame) {
                true
            } else {
                data.insert_temp(id, frame);
                false
            }
        }) {
            return;
        }
        let message = if self.explorer.toggle_label_references(key) {
            format!("Showing references to {key}")
        } else {
            "Restored Explorer layout".into()
        };
        self.report_action(super::NoticeKind::Info, message);
        context.request_repaint();
    }

    pub(super) fn toggle_reference_at_caret(&mut self, context: &egui::Context) {
        if let Some(reference) = self
            .source_cursor_index(context)
            .and_then(|caret| self.editor_data.tex_reference_at(caret))
        {
            self.toggle_reference_panel(&reference.key, context);
        } else {
            self.report_action(
                super::NoticeKind::Info,
                "Place the caret on a TeX label or reference",
            );
        }
    }

    pub(super) fn tex_reference_index_is_current(&self) -> bool {
        self.preview_document_kind() == crate::document::DocumentKind::Tex
            && self.tex_reference_index_is_settled()
            && self.tex_reference_index_applies()
    }

    fn tex_reference_index_is_settled(&self) -> bool {
        !self.project_index_deadline.is_pending()
            && !self.project_index_job.is_running()
            && self.activity.index_error.is_none()
    }

    fn tex_reference_index_applies(&self) -> bool {
        self.current_is_preview_document()
            || self.document().path().as_ref().is_some_and(|path| {
                self.project_index.subfiles.contains(path)
                    || self
                        .current_tex_build()
                        .is_some_and(|build| build.entry == *path)
            })
    }

    pub(super) fn prepare_tex_inline_hints(&mut self, ui: &egui::Ui) -> Option<Arc<InlineHints>> {
        let cache = source_editor_id(ui.ctx()).with("tex-inline-hints");
        if self.document().kind() != crate::document::DocumentKind::Tex
            || self.preview_document_kind() != crate::document::DocumentKind::Tex
        {
            ui.ctx()
                .data_mut(|data| data.remove::<Arc<InlineHints>>(cache));
            return None;
        }
        let index_ready = self.tex_reference_index_is_settled();
        if index_ready && !self.tex_reference_index_applies() {
            ui.ctx()
                .data_mut(|data| data.remove::<Arc<InlineHints>>(cache));
            return None;
        }
        let settings = self.settings.tex_inline_hints;
        let inline_numbers =
            self.settings.tex_number_hint_placement == TexNumberHintPlacement::Inline;
        let document = self.document().key();
        let document_path = self.document().path();
        let preview_document = self
            .tab_preview_document()
            .filter(|_| self.tabs.uses_designated_preview())
            .unwrap_or_else(|| self.document());
        let preview_owner = DocumentKey {
            revision: 0,
            ..preview_document.key()
        };
        let preview_path = preview_document.path();
        let cached = ui
            .ctx()
            .data(|data| data.get_temp::<Arc<InlineHints>>(cache))
            .filter(|cached| {
                cached.document.owner == document.owner
                    && cached.document.epoch == document.epoch
                    && cached.document_path == *document_path
                    && cached.preview_owner == preview_owner
                    && cached.preview_path == *preview_path
            });
        if cached.is_none() && !index_ready {
            ui.ctx()
                .data_mut(|data| data.remove::<Arc<InlineHints>>(cache));
            return None;
        }

        let index = &self.project_index;
        let live_index = index_ready.then_some(&index.tex_label_definitions);
        let live_artifact = (index_ready && inline_numbers)
            .then(|| self.preview.content.artifact_key())
            .flatten();
        let artifact =
            live_artifact.or_else(|| inline_numbers.then(|| cached.as_ref()?.artifact).flatten());
        let index_identity = live_index
            .cloned()
            .or_else(|| cached.as_ref()?.index_identity.clone());
        let font = theme::annotation_font();
        let color = ui.visuals().weak_text_color();
        let project_changed = match (
            &index_identity,
            cached
                .as_ref()
                .and_then(|hint| hint.index_identity.as_ref()),
        ) {
            (Some(next), Some(previous)) => !Arc::ptr_eq(next, previous),
            (None, None) => false,
            _ => true,
        };
        if let Some(cached) = &cached
            && cached.document == document
            && cached.artifact == artifact
            && !project_changed
            && cached.settings == settings
            && cached.font == font
            && cached.color == color
            && (cached.hints.is_empty()
                || cached.layout_handle.as_ref().is_some_and(|handle| {
                    ui.fonts_mut(|fonts| fonts.reuse_layout(handle).is_some())
                }))
        {
            return (!cached.hints.is_empty()).then(|| cached.clone());
        }
        let refresh_details = index_ready
            && (project_changed
                || cached
                    .as_ref()
                    .is_none_or(|hints| hints.document != document || hints.settings != settings));
        let refresh_numbers = live_artifact.is_some()
            && (project_changed
                || cached
                    .as_ref()
                    .is_none_or(|hints| hints.document != document || hints.artifact != artifact));
        let document_path = document_path.clone();
        let preview_path = preview_path.clone();
        let source = self.editor_data.source_snapshot();
        let mut drafts = retain_hints(
            cached.as_deref(),
            &source,
            &mut self.editor_data,
            inline_numbers && !refresh_numbers,
            if refresh_details {
                no_project_hints()
            } else {
                settings
            },
        );
        let indexed_paths = document_path
            .as_ref()
            .filter(|_| refresh_details && settings.resolved_paths)
            .and_then(|path| index.tex_resolved_path_hints.get(path))
            .map_or(&[][..], |paths| paths.for_source(&source));
        if refresh_details || refresh_numbers {
            let fresh = collect_hints(
                &mut self.editor_data,
                index,
                refresh_numbers
                    .then(|| self.preview.compiled_tex_labels())
                    .flatten(),
                indexed_paths,
                if refresh_details {
                    settings
                } else {
                    no_project_hints()
                },
            );
            for (byte_end, mut draft) in fresh {
                if let Some(retained) = drafts.remove(&byte_end) {
                    draft.number = draft.number.or(retained.number);
                    draft.detail = draft.detail.or(retained.detail);
                }
                drafts.insert(byte_end, draft);
            }
        }
        let mut layouts = HashMap::new();
        let mut layout_handle = None;
        let hints = drafts
            .into_iter()
            .map(|(byte_end, draft)| {
                let display = draft.text();
                let text = layouts
                    .entry(display.clone())
                    .or_insert_with(|| {
                        ui.fonts_mut(|fonts| {
                            let job =
                                LayoutJob::simple(display, font.clone(), color, f32::INFINITY);
                            if layout_handle.is_some() {
                                fonts.layout_job(job)
                            } else {
                                let (text, handle) = fonts.layout_job_with_handle(job);
                                layout_handle = Some(handle);
                                text
                            }
                        })
                    })
                    .clone();
                Hint {
                    end: draft.end,
                    byte_start: draft.byte_start,
                    byte_end,
                    text,
                    number: draft.number,
                    detail: draft.detail,
                }
            })
            .collect();
        let prepared = Arc::new(InlineHints {
            document,
            document_path,
            preview_owner,
            preview_path,
            artifact,
            index_identity,
            settings,
            source,
            font,
            color,
            layout_handle,
            hints,
        });
        ui.ctx()
            .data_mut(|data| data.insert_temp(cache, prepared.clone()));
        (!prepared.hints.is_empty()).then_some(prepared)
    }
}

fn no_project_hints() -> TexInlineHintSettings {
    TexInlineHintSettings {
        citation_summaries: false,
        label_counts: false,
        resolved_paths: false,
    }
}

fn retain_hints(
    cached: Option<&InlineHints>,
    source: &Arc<str>,
    data: &mut crate::editor_data::EditorDerivedData,
    numbers: bool,
    settings: TexInlineHintSettings,
) -> BTreeMap<usize, Draft> {
    let Some(cached) = cached.filter(|hints| !hints.hints.is_empty()) else {
        return BTreeMap::new();
    };
    let changed = !Arc::ptr_eq(&cached.source, source);
    mapped_anchors(cached, source)
        .filter_map(|(hint, bytes)| {
            let number = hint.number.as_ref().filter(|_| numbers);
            let detail = hint.detail.as_ref().filter(|detail| match detail.kind {
                DetailKind::Citation => settings.citation_summaries,
                DetailKind::LabelCount { .. } => settings.label_counts,
                DetailKind::Path => settings.resolved_paths,
            });
            if number.is_none() && detail.is_none()
                || changed
                    && (!data.tex_hint_command_is_active(bytes.start)
                        || !path_target_still_ends(source, bytes.end, detail))
            {
                return None;
            }
            Some((
                bytes.end,
                Draft {
                    end: data.byte_to_char(bytes.end),
                    byte_start: bytes.start,
                    number: number.cloned(),
                    detail: detail.cloned(),
                },
            ))
        })
        .collect()
}

fn mapped_anchors<'a>(
    cached: &'a InlineHints,
    source: &str,
) -> impl Iterator<Item = (&'a Hint, Range<usize>)> + use<'a> {
    let before = cached.source.as_ref();
    // Each revision keeps one snapshot. The common edges cover ordinary
    // edits; formatting can leave unchanged anchors between disjoint edits.
    let (prefix, suffix) = if std::ptr::eq(before, source) {
        (before.len(), 0)
    } else {
        let prefix = before
            .bytes()
            .zip(source.bytes())
            .take_while(|(old, new)| old == new)
            .count();
        let suffix = before.as_bytes()[prefix..]
            .iter()
            .rev()
            .zip(source.as_bytes()[prefix..].iter().rev())
            .take_while(|(old, new)| old == new)
            .count();
        (prefix, suffix)
    };
    let old_suffix = before.len() - suffix;
    let new_suffix = source.len() - suffix;
    let middle = if cached
        .hints
        .iter()
        .any(|hint| hint.byte_start < old_suffix && hint.byte_end > prefix)
    {
        unchanged_middle(before, source, prefix, old_suffix, new_suffix)
    } else {
        Vec::new()
    };
    cached.hints.iter().filter_map(move |hint| {
        let (start, end) = if hint.byte_end <= prefix {
            (hint.byte_start, hint.byte_end)
        } else if hint.byte_start >= old_suffix {
            (
                new_suffix + hint.byte_start - old_suffix,
                new_suffix + hint.byte_end - old_suffix,
            )
        } else {
            let index = middle.partition_point(|span| span.before.end < hint.byte_end);
            let span = middle
                .get(index)
                .filter(|span| span.before.start <= hint.byte_start)?;
            (
                span.after_start + hint.byte_start - span.before.start,
                span.after_start + hint.byte_end - span.before.start,
            )
        };
        Some((hint, start..end))
    })
}

fn path_target_still_ends(source: &str, end: usize, detail: Option<&Detail>) -> bool {
    // Bare \input ends at a delimiter. An insertion at its old end must
    // invalidate the old file hint even if the rest of the command survived.
    !matches!(detail.map(|value| &value.kind), Some(DetailKind::Path))
        || matches!(source.as_bytes()[end - 1], b'}' | b'"')
        || source.as_bytes().get(end).is_none_or(|byte| {
            byte.is_ascii_whitespace() || matches!(byte, b'%' | b'\\' | b'{' | b'}')
        })
}

struct UnchangedSpan {
    before: Range<usize>,
    after_start: usize,
}

fn unchanged_middle(
    before: &str,
    after: &str,
    prefix: usize,
    before_suffix: usize,
    after_suffix: usize,
) -> Vec<UnchangedSpan> {
    const MAX_ALIGNMENT_BYTES: usize = 512 * 1024;
    const MAX_ALIGNMENT_LINES: usize = 4096;
    // The byte common edges can land inside a Unicode character. Extend to
    // physical line boundaries before taking a source slice.
    let before_middle = &before.as_bytes()[prefix..before_suffix];
    let after_middle = &after.as_bytes()[prefix..after_suffix];
    if before_middle.len().max(after_middle.len()) > MAX_ALIGNMENT_BYTES
        || !before_middle.contains(&b'\n')
        || !after_middle.contains(&b'\n')
    {
        return Vec::new();
    }
    let complete_lines = |source: &str, suffix: usize| {
        let bytes = source.as_bytes();
        let start = bytes[..prefix]
            .iter()
            .rposition(|&byte| byte == b'\n')
            .map_or(0, |newline| newline + 1);
        let end = bytes[suffix..]
            .iter()
            .position(|&byte| byte == b'\n')
            .map_or(bytes.len(), |newline| suffix + newline + 1);
        start..end
    };
    let old = complete_lines(before, before_suffix);
    let new = complete_lines(after, after_suffix);
    if old.len().max(new.len()) > MAX_ALIGNMENT_BYTES {
        return Vec::new();
    }
    let lines = |source| {
        str::split_inclusive(source, '\n')
            .take(MAX_ALIGNMENT_LINES + 1)
            .collect::<Vec<_>>()
    };
    let old_lines = lines(&before[old.clone()]);
    let new_lines = lines(&after[new.clone()]);
    if old_lines.len().max(new_lines.len()) > MAX_ALIGNMENT_LINES {
        return Vec::new();
    }
    let old_keys: Vec<_> = old_lines.iter().map(|line| line.trim()).collect();
    let new_keys: Vec<_> = new_lines.iter().map(|line| line.trim()).collect();
    let pairs = crate::git::line_diff::align_line_slices(&old_keys, &new_keys, |a, b| a == b);
    let mut spans: Vec<UnchangedSpan> = Vec::new();
    let (mut old_at, mut new_at) = (old.start, new.start);
    for pair in pairs {
        let old_line = pair.old.map_or("", |index| old_lines[index]);
        let new_line = pair.new.map_or("", |index| new_lines[index]);
        if !pair.changed {
            let (start, end, after_start) = if old_line == new_line {
                (old_at, old_at + old_line.len(), new_at)
            } else {
                let trimmed = old_keys[pair.old.expect("unchanged line has an old index")];
                let start = old_at + old_line.len() - old_line.trim_start().len();
                let after_start = new_at + new_line.len() - new_line.trim_start().len();
                (start, start + trimmed.len(), after_start)
            };
            if let Some(previous) = spans.last_mut().filter(|previous| {
                previous.before.end == start
                    && previous.after_start + previous.before.len() == after_start
            }) {
                previous.before.end = end;
            } else if start < end {
                spans.push(UnchangedSpan {
                    before: start..end,
                    after_start,
                });
            }
        }
        old_at += old_line.len();
        new_at += new_line.len();
    }
    spans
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
                        format!("{count} refs").into()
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
                        byte_start: target.byte_start,
                        number: number.map(Arc::from),
                        detail,
                    },
                );
            }
        }
    }
    if settings.citation_summaries && !index.tex_citations.is_empty() {
        for target in data.tex_citation_hint_targets() {
            if let Some(text) = citation_summary(target.keys, &index.tex_citations) {
                hints.insert(
                    target.byte_end,
                    Draft {
                        end: target.end,
                        byte_start: target.byte_start,
                        number: None,
                        detail: Some(Detail {
                            kind: DetailKind::Citation,
                            text: text.into(),
                        }),
                    },
                );
            }
        }
    }
    if settings.resolved_paths {
        for hint in paths {
            hints.insert(
                hint.bytes.end,
                Draft {
                    end: data.byte_to_char(hint.bytes.end),
                    byte_start: hint.bytes.start,
                    number: None,
                    detail: Some(Detail {
                        kind: DetailKind::Path,
                        text: hint.text.clone(),
                    }),
                },
            );
        }
    }
    hints
}

fn citation_summary(
    keys: &[String],
    bibliography: &HashMap<String, crate::project_index::Citation>,
) -> Option<String> {
    let mut seen = HashSet::new();
    let mut resolved = keys
        .iter()
        .filter(|key| seen.insert(key.as_str()))
        .filter_map(|key| bibliography.get(key)?.summary.as_deref());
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

pub(super) struct HintLayout<'a> {
    hints: Cow<'a, [Hint]>,
    color: Color32,
}

impl InlineHints {
    pub(super) fn for_buffer(&self, source: &str) -> HintLayout<'_> {
        // TextEdit relayouts the mutable buffer before the document snapshot
        // advances. Reserve and paint the same surviving anchors in that pass.
        let hints = if source == self.source.as_ref() {
            Cow::Borrowed(self.hints.as_slice())
        } else {
            Cow::Owned(self.project_anchors(source))
        };
        HintLayout {
            hints,
            color: self.color,
        }
    }

    fn project_anchors(&self, source: &str) -> Vec<Hint> {
        let mut ignored = None;
        let mut previous_end = 0;
        let mut end_chars = 0;
        mapped_anchors(self, source)
            .filter_map(|(hint, bytes)| {
                if !path_target_still_ends(source, bytes.end, hint.detail.as_ref()) {
                    return None;
                }
                let preceding_slashes = source.as_bytes()[..bytes.start]
                    .iter()
                    .rev()
                    .take_while(|&&byte| byte == b'\\')
                    .count();
                if !preceding_slashes.is_multiple_of(2) {
                    return None;
                }
                let ignored =
                    ignored.get_or_insert_with(|| crate::delimiters::tex_ignored_ranges(source));
                let index = ignored.partition_point(|range| range.end <= bytes.start);
                if ignored
                    .get(index)
                    .is_some_and(|range| range.contains(&bytes.start))
                {
                    return None;
                }
                end_chars += source[previous_end..bytes.end].chars().count();
                previous_end = bytes.end;
                Some(Hint {
                    end: end_chars,
                    byte_start: bytes.start,
                    byte_end: bytes.end,
                    ..hint.clone()
                })
            })
            .collect()
    }
}

impl HintLayout<'_> {
    pub(super) fn reserve(&self, job: &mut LayoutJob) {
        let wrap_width = job.wrap.max_width;
        reserve_space(
            job,
            self.hints
                .iter()
                .map(|hint| (hint.byte_end, hint.width()))
                .filter(|(_, width)| *width <= wrap_width),
        );
    }

    pub(super) fn keep_wrapped_tails(
        &self,
        context: &egui::Context,
        original: Arc<Galley>,
    ) -> Arc<Galley> {
        if self.hints.is_empty() || !original.job.wrap.max_width.is_finite() {
            return original;
        }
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
        document: DocumentKey,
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
                                document.owner,
                                document.epoch,
                                document.revision,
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
    fn retiring_a_source_viewport_releases_only_its_inline_hints() {
        let context = egui::Context::default();
        context
            .run_ui(Default::default(), |ui| {
                let editor = source_editor_id(ui.ctx());
                let sibling = egui::Id::new("other-source-viewport");
                let key = DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(1), 0, 0);
                let font = FontId::monospace(10.0);
                let galley = ui.painter().layout_no_wrap(
                    r"See \ref{x}.".into(),
                    font.clone(),
                    Color32::WHITE,
                );
                let hints = Arc::new(InlineHints {
                    document: key,
                    document_path: None,
                    preview_owner: key,
                    preview_path: None,
                    artifact: None,
                    index_identity: None,
                    settings: TexInlineHintSettings::default(),
                    source: r"See \ref{x}.".into(),
                    font,
                    color: Color32::WHITE,
                    layout_handle: None,
                    hints: Vec::new(),
                });
                ui.ctx().data_mut(|data| {
                    for editor in [editor, sibling] {
                        data.insert_temp(editor.with("tex-inline-hints"), hints.clone());
                        data.insert_temp(
                            editor.with("tex-inline-hint-tail-layout"),
                            (galley.clone(), galley.clone()),
                        );
                    }
                });
                super::super::clear_source_viewport_cache(ui.ctx());
                ui.ctx().data(|data| {
                    for (editor, retained) in [(editor, false), (sibling, true)] {
                        assert_eq!(
                            data.get_temp::<Arc<InlineHints>>(editor.with("tex-inline-hints"))
                                .is_some(),
                            retained
                        );
                        assert_eq!(
                            data.get_temp::<CachedTailLayout>(
                                editor.with("tex-inline-hint-tail-layout")
                            )
                            .is_some(),
                            retained
                        );
                    }
                });
            })
            .drop_without_applying_deltas();
    }

    #[test]
    fn typing_frame_keeps_unaffected_badges_and_discards_newly_commented_commands() {
        let context = egui::Context::default();
        let source = "before \\ref{x} after\n\\ref{y} here";
        let mut buffer = source.to_owned();
        let editor = egui::Id::new("inline-hint-editing");
        let mut prepared = None;
        context
            .run_ui(Default::default(), |ui| {
                let font = FontId::monospace(10.0);
                let text = ui
                    .painter()
                    .layout_no_wrap("1".into(), font.clone(), Color32::WHITE);
                let hints = [r"\ref{x}", r"\ref{y}"]
                    .into_iter()
                    .map(|command| {
                        let byte_start = source.find(command).unwrap();
                        let byte_end = byte_start + command.len();
                        Hint {
                            byte_start,
                            byte_end,
                            end: byte_end,
                            text: text.clone(),
                            number: Some("1".into()),
                            detail: None,
                        }
                    })
                    .collect();
                let key = DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(1), 0, 0);
                prepared = Some(InlineHints {
                    document: key,
                    document_path: None,
                    preview_owner: key,
                    preview_path: None,
                    artifact: None,
                    index_identity: None,
                    settings: TexInlineHintSettings::default(),
                    source: source.into(),
                    font,
                    color: Color32::WHITE,
                    layout_handle: None,
                    hints,
                });
                ui.memory_mut(|memory| memory.request_focus(editor));
            })
            .drop_without_applying_deltas();
        let prepared = prepared.unwrap();

        for (input, surviving) in [("α", vec![0, 1]), ("%", vec![1])] {
            context
                .run_ui(
                    egui::RawInput {
                        events: vec![egui::Event::Text(input.to_owned())],
                        ..Default::default()
                    },
                    |ui| {
                        let mut rendered = None;
                        let mut layouter = |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, width| {
                            let mut job = LayoutJob::simple(
                                buffer.as_str().into(),
                                FontId::monospace(14.0),
                                Color32::WHITE,
                                width,
                            );
                            let hints = prepared.for_buffer(buffer.as_str());
                            hints.reserve(&mut job);
                            let galley = hints.keep_wrapped_tails(
                                ui.ctx(),
                                ui.fonts_mut(|fonts| fonts.layout_job(job)),
                            );
                            rendered = Some((hints, galley.job.clone()));
                            galley
                        };
                        let output = egui::TextEdit::multiline(&mut buffer)
                            .id(editor)
                            .cursor_at_end(false)
                            .layouter(&mut layouter)
                            .show(ui);
                        assert!(output.response.changed());
                        let (hints, job) = rendered.unwrap();
                        assert!(Arc::ptr_eq(&job, &output.galley.job));
                        assert_eq!(output.galley.job.text, buffer);
                        assert_eq!(hints.hints.len(), surviving.len());
                        let cursor = CursorIndex::new(&output.galley);
                        for (hint, &old) in hints.hints.iter().zip(&surviving) {
                            assert!(Arc::ptr_eq(&hint.text, &prepared.hints[old].text));
                            let old = &prepared.hints[old];
                            assert_eq!(
                                buffer[hint.byte_start..hint.byte_end],
                                source[old.byte_start..old.byte_end]
                            );
                            assert_eq!(hint.end, buffer[..hint.byte_end].chars().count());
                            let at = cursor
                                .layout(&output.galley, egui::text::CCursor::new(hint.end - 1));
                            let viewport =
                                Rect::from_min_size(output.galley_pos, output.galley.size());
                            assert!(
                                hint_rect(
                                    &output.galley.rows[at.row],
                                    hint,
                                    cursor.row_start(at.row),
                                    output.galley_pos.to_vec2(),
                                    viewport,
                                )
                                .is_some()
                            );
                        }
                    },
                )
                .drop_without_applying_deltas();
        }
    }

    #[test]
    fn pre_pdf_hints_use_current_glyphs_when_the_font_atlas_changes() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let main = root.join("paper.tex");
        let source = r"\addbibresource{refs.bib}
\section{The estimates}\label{sec:a}
See \cite{Li:Energy} and Section~\ref{sec:a}.";
        std::fs::write(&main, source).unwrap();
        std::fs::write(
            root.join("refs.bib"),
            "@article{Li:Energy, author={Li, D.}, title={Energy}, year={2014}}",
        )
        .unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.clone());
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            main.clone(),
            crate::document::DocumentKind::Tex,
            None,
        );
        app.tabs.adopt_active_preview();
        app.project_index = crate::project_index::analyze_project(&root, &main, &BTreeMap::new());
        app.prepare_editor_source_data();
        let frame = |app: &mut EditorApp, prime: bool| {
            let mut prepared = None;
            context
                .run_ui(Default::default(), |ui| {
                    let font = theme::annotation_font();
                    let color = ui.visuals().weak_text_color();
                    if prime {
                        // A different first paint after startup assigns these texels
                        // to other symbols, without changing font metrics or scale.
                        let _ = ui.painter().layout_no_wrap(
                            "αβγδεζηθικλμνξοπρστυφχψω".into(),
                            font.clone(),
                            color,
                        );
                    }
                    let hints = app.prepare_tex_inline_hints(ui).unwrap();
                    assert_eq!(hints.hints.len(), 3);
                    for hint in &hints.hints {
                        let fresh = ui.painter().layout_no_wrap(
                            hint.text.text().to_owned(),
                            font.clone(),
                            color,
                        );
                        let texels = |g: &Galley| {
                            g.rows[0]
                                .visuals
                                .mesh
                                .vertices
                                .iter()
                                .map(|v| v.uv)
                                .collect::<Vec<_>>()
                        };
                        assert_eq!(
                            texels(&hint.text),
                            texels(&fresh),
                            "stale glyphs for {}",
                            hint.text.text()
                        );
                    }
                    prepared = Some(hints);
                })
                .drop_without_applying_deltas();
            prepared.unwrap()
        };
        let initial = frame(&mut app, false);
        assert!(initial.artifact.is_none());
        assert_eq!(initial.hints[1].text.text(), "1 ref");
        assert!(Arc::ptr_eq(&initial, &frame(&mut app, false)));
        app.project_index_deadline
            .schedule(std::time::Instant::now());
        theme::recreate_test_font_atlas(&context);
        let refreshed = frame(&mut app, true);
        assert!(!Arc::ptr_eq(&initial, &refreshed));
        assert!(Arc::ptr_eq(&refreshed, &frame(&mut app, false)));
    }

    #[test]
    fn a_save_refresh_retains_hints_until_each_replacement_is_admitted() {
        use crate::{
            app::{CCursor, CCursorRange},
            document::DocumentKind,
            project_index::analyze_project,
            tex::labels::{AuxRecord, CompiledLabels, aux_record},
        };

        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let main = root.join("paper.tex");
        let source = concat!(
            "\\label{sec:a}\n\\ref{sec:a}\n",
            "\\addbibresource{refs.bib}\n\\cite{evans}\n\\input proof\n"
        );
        std::fs::write(&main, source).unwrap();
        std::fs::write(root.join("proof.tex"), "").unwrap();
        std::fs::write(
            root.join("refs.bib"),
            "@book{evans, author = {Evans, Lawrence C.}, year = {2010}, title = {PDE}}",
        )
        .unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.clone());
        app.document_mut().replace_loaded_unprojected(
            source.into(),
            main.clone(),
            DocumentKind::Tex,
            None,
        );
        app.tabs.adopt_active_preview();
        app.project_index = analyze_project(&root, &main, &BTreeMap::new());
        let Some(AuxRecord::Label(key, label)) = aux_record(r"\newlabel{sec:a}{{1}{1}}") else {
            panic!("fixture should be a label");
        };
        let mut labels = CompiledLabels::default();
        labels.record(key, label);
        app.preview.accept_compiler_artifact(
            ArtifactKey::unversioned(app.document().revision()),
            Arc::from(b"fixture PDF".as_slice()),
            Some(Arc::new(labels)),
        );
        let prepare = |app: &mut EditorApp| {
            app.prepare_editor_source_data();
            let mut hints = None;
            context
                .run_ui(Default::default(), |ui| {
                    hints = app.prepare_tex_inline_hints(ui);
                })
                .drop_without_applying_deltas();
            hints
        };
        let initial = prepare(&mut app).unwrap();
        assert_eq!(initial.hints.len(), 5);
        assert_eq!(initial.hints[0].number.as_deref(), Some("1"));
        assert_eq!(
            initial.hints[0].detail.as_ref().unwrap().text.as_ref(),
            "1 ref"
        );

        app.project_index_deadline
            .schedule(std::time::Instant::now());
        app.preview.content.invalidate();
        let pending = prepare(&mut app).unwrap();
        assert!(Arc::ptr_eq(&initial, &pending));

        let cursor = CCursorRange::one(CCursor::new(0));
        app.document_mut()
            .edit(cursor, |text| text.insert_str(0, "α\n"));
        let shifted = prepare(&mut app).unwrap();
        assert_eq!(shifted.hints.len(), initial.hints.len());
        for (before, after) in initial.hints.iter().zip(&shifted.hints) {
            assert_eq!(after.end, before.end + 2);
            assert_eq!(after.byte_end, before.byte_end + "α\n".len());
        }

        app.document_mut().edit(cursor, |text| {
            *text = text
                .replace("α\n", "α formatted\n")
                .replace(r"\ref{sec:a}", r"  \ref{sec:a}")
                .replace(r"\input proof", r"  \input proof");
        });
        let formatted = prepare(&mut app).unwrap();
        assert_eq!(formatted.hints.len(), shifted.hints.len());
        for (before, after) in shifted.hints.iter().zip(&formatted.hints) {
            assert_eq!(
                shifted.source[before.byte_start..before.byte_end],
                formatted.source[after.byte_start..after.byte_end]
            );
            assert_eq!(before.text.text(), after.text.text());
        }

        app.document_mut().edit(cursor, |text| {
            *text = text.replace(r"\ref{sec:a}", r"\ref{sec:b}");
        });
        let retained = prepare(&mut app).unwrap();
        assert_eq!(retained.hints.len(), 4);
        assert_eq!(retained.hints[0].number.as_deref(), Some("1"));
        assert_eq!(
            retained.hints[0].detail.as_ref().unwrap().text.as_ref(),
            "1 ref"
        );

        std::fs::write(&main, app.document().source()).unwrap();
        app.project_index_deadline.clear();
        app.project_index = analyze_project(&root, &main, &BTreeMap::new());
        let reindexed = prepare(&mut app).unwrap();
        assert_eq!(reindexed.hints[0].number.as_deref(), Some("1"));
        assert_eq!(
            reindexed.hints[0].detail.as_ref().unwrap().text.as_ref(),
            "0 refs"
        );

        app.preview.accept_compiler_artifact(
            ArtifactKey::unversioned(app.document().revision()),
            Arc::from(b"new fixture PDF".as_slice()),
            Some(Arc::new(CompiledLabels::default())),
        );
        let rebuilt = prepare(&mut app).unwrap();
        assert_eq!(rebuilt.hints.len(), 4);
        assert!(rebuilt.hints.iter().all(|hint| hint.number.is_none()));

        app.project_index_deadline
            .schedule(std::time::Instant::now());
        app.settings.tex_inline_hints.citation_summaries = false;
        let filtered = prepare(&mut app).unwrap();
        assert_eq!(filtered.hints.len(), 3);
        assert!(matches!(
            filtered.hints[1].detail.as_ref().unwrap().kind,
            DetailKind::Path
        ));
        app.document_mut().edit(cursor, |text| {
            *text = text.replace(r"\input proof", r"\input proof-other");
        });
        let retained = prepare(&mut app).unwrap();
        assert_eq!(retained.hints.len(), 2);

        app.document_mut().replace_loaded_unprojected(
            source.into(),
            root.join("different.tex"),
            DocumentKind::Tex,
            None,
        );
        assert!(prepare(&mut app).is_none());
    }

    #[test]
    fn project_hints_resolve_without_a_pdf_and_keep_exact_source_anchors() {
        use crate::document::{DocumentKind, DocumentSnapshot};
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let main = root.join("paper.tex");
        let source = concat!(
            "\\addbibresource{refs.bib}\n",
            "\\bibliography{refs, extras}\n",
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
        std::fs::write(root.join("extras.bib"), "").unwrap();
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
        assert_eq!(
            hints[&anchor(r"\addbibresource{refs.bib}")].text(),
            "refs.bib"
        );
        assert_eq!(
            hints[&anchor(r"\bibliography{refs, extras}")].text(),
            "refs.bib, extras.bib"
        );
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
                    byte_start: 0,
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
