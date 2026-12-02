//! Coordinate conversion and atomic application of LSP text edits.
//!
//! LSP positions use UTF-16 columns, while the editor uses Unicode-scalar
//! offsets. Keeping that conversion here prevents UI types from leaking into
//! the formatter protocol and gives an entire edit batch one indexing pass.

use std::ops::Range;

mod formatting;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ScalarOffset(usize);
impl ScalarOffset {
    pub const fn new(value: usize) -> Self {
        Self(value)
    }
    pub const fn get(self) -> usize {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ByteOffset(usize);
impl ByteOffset {
    pub fn checked(source: &str, value: usize) -> Option<Self> {
        source.is_char_boundary(value).then_some(Self(value))
    }
    pub const fn get(self) -> usize {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScalarRange(Range<usize>);
impl ScalarRange {
    pub fn start(&self) -> ScalarOffset {
        ScalarOffset(self.0.start)
    }
    pub fn end(&self) -> ScalarOffset {
        ScalarOffset(self.0.end)
    }
    /// Conversion at the UI boundary, where egui owns scalar cursor indices.
    pub fn into_range(self) -> Range<usize> {
        self.0
    }
}

use serde::{Deserialize, Serialize};

macro_rules! column_type {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(u32);
        impl $name {
            pub const fn new(value: u32) -> Self {
                Self(value)
            }
            pub const fn get(self) -> u32 {
                self.0
            }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}
column_type!(LineIndex);
column_type!(Utf16Column);
column_type!(ScalarColumn);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspPosition {
    /// Zero-based line number.
    pub line: LineIndex,
    /// Zero-based UTF-16 code-unit offset, as required by LSP.
    pub character: Utf16Column,
}
impl LspPosition {
    /// Decode known protocol units; editor offsets require the source index.
    pub const fn new(line: u32, utf16_column: u32) -> Self {
        Self {
            line: LineIndex::new(line),
            character: Utf16Column::new(utf16_column),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspRange {
    pub start: LspPosition,
    pub end: LspPosition,
}

/// A standard LSP text edit returned by `textDocument/formatting`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspTextEdit {
    pub range: LspRange,
    pub new_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedTextEdits {
    pub text: String,
    pub mapped_offsets: [ScalarOffset; 2],
}

pub fn range_to_scalar_range(source: &str, range: &LspRange) -> ScalarRange {
    SourceIndex::new(source).scalar_range(range)
}

pub fn apply_text_edits(
    source: &str,
    edits: &[LspTextEdit],
    offsets: [ScalarOffset; 2],
) -> Result<AppliedTextEdits, String> {
    apply_edits(source, edits, offsets, CursorMapping::ReplacementEnd)
}

/// Formatting can replace the complete document while preserving its text
/// anchors. The ordinary edit policy still moves inside a replacement to its
/// end, which callers such as completion rely on.
pub fn apply_formatting_edits(
    source: &str,
    edits: &[LspTextEdit],
    offsets: [ScalarOffset; 2],
) -> Result<AppliedTextEdits, String> {
    apply_edits(source, edits, offsets, CursorMapping::Formatting)
}

#[derive(Clone, Copy)]
enum CursorMapping {
    ReplacementEnd,
    Formatting,
}

fn apply_edits(
    source: &str,
    edits: &[LspTextEdit],
    offsets: [ScalarOffset; 2],
    mapping: CursorMapping,
) -> Result<AppliedTextEdits, String> {
    let index = SourceIndex::new(source);
    let resolved = resolve_text_edits(&index, edits)?;
    let map = |offset: ScalarOffset| {
        ScalarOffset::new(map_char_offset(&index, offset.get(), &resolved, mapping))
    };
    let first = map(offsets[0]);
    let second = if offsets[0] == offsets[1] {
        first
    } else {
        map(offsets[1])
    };
    Ok(AppliedTextEdits {
        text: apply_resolved_text_edits(source, &resolved),
        mapped_offsets: [first, second],
    })
}

/// Converts an editor scalar offset to Tinymist preview's zero-based scalar
/// line and column. This preview command deliberately differs from LSP UTF-16.
pub fn scalar_position_at(source: &str, char_index: ScalarOffset) -> (LineIndex, ScalarColumn) {
    let mut line = 0_u32;
    let mut character = 0_u32;
    for value in source.chars().take(char_index.get()) {
        if value == '\n' {
            line = line.saturating_add(1);
            character = 0;
        } else {
            character = character.saturating_add(1);
        }
    }
    (LineIndex::new(line), ScalarColumn::new(character))
}

/// Converts an editor Unicode-scalar offset to a standard zero-based LSP
/// position. Unlike preview navigation, the column counts UTF-16 code units.
///
/// ```compile_fail
/// use tiptoptyp_core::text::{ByteOffset, lsp_position_at_scalar};
/// lsp_position_at_scalar("é", ByteOffset::checked("é", 2).unwrap());
/// ```
pub fn lsp_position_at_scalar(source: &str, char_index: ScalarOffset) -> LspPosition {
    let mut line = 0_u32;
    let mut character = 0_u32;
    for value in source.chars().take(char_index.get()) {
        if value == '\n' {
            line = line.saturating_add(1);
            character = 0;
        } else {
            character = character.saturating_add(value.len_utf16() as u32);
        }
    }
    LspPosition::new(line, character)
}

#[derive(Debug, Clone, Copy)]
struct LineStart {
    byte: usize,
    character: usize,
}

#[derive(Debug)]
pub struct SourceIndex<'a> {
    source: &'a str,
    lines: Vec<LineStart>,
    char_len: usize,
}

impl<'a> SourceIndex<'a> {
    pub fn new(source: &'a str) -> Self {
        let mut lines = vec![LineStart {
            byte: 0,
            character: 0,
        }];
        let mut char_len = 0;
        for (byte, character) in source.char_indices() {
            char_len += 1;
            if character == '\n' {
                lines.push(LineStart {
                    byte: byte + 1,
                    character: char_len,
                });
            }
        }
        Self {
            source,
            lines,
            char_len,
        }
    }

    pub fn scalar_range(&self, range: &LspRange) -> ScalarRange {
        let start = self.permissive_char_offset(&range.start);
        let end = self.permissive_char_offset(&range.end).max(start);
        ScalarRange(start..end)
    }

    pub fn position_at_scalar(&self, scalar: ScalarOffset) -> LspPosition {
        let scalar = scalar.get().min(self.char_len);
        let line = self
            .lines
            .partition_point(|start| start.character <= scalar)
            - 1;
        let start = self.lines[line];
        let utf16 = self.source[start.byte..]
            .chars()
            .take(scalar - start.character)
            .map(char::len_utf16)
            .sum::<usize>();
        LspPosition::new(
            u32::try_from(line).unwrap_or(u32::MAX),
            u32::try_from(utf16).unwrap_or(u32::MAX),
        )
    }

    /// Check the same ranges and ordering as application, without copying
    /// the source or constructing a replacement document.
    pub fn validate_edits<'b>(
        &self,
        edits: impl IntoIterator<Item = &'b LspTextEdit>,
    ) -> Result<(), String> {
        resolve_text_edits(self, edits).map(drop)
    }

    fn line(&self, line: LineIndex, strip_carriage_return: bool) -> Option<IndexedLine<'a>> {
        let index = line.get() as usize;
        let start = *self.lines.get(index)?;
        let mut end_byte = self
            .lines
            .get(index + 1)
            .map_or(self.source.len(), |next| next.byte);
        if end_byte > start.byte && self.source.as_bytes().get(end_byte - 1) == Some(&b'\n') {
            end_byte -= 1;
        }
        if strip_carriage_return
            && end_byte > start.byte
            && self.source.as_bytes().get(end_byte - 1) == Some(&b'\r')
        {
            end_byte -= 1;
        }
        Some(IndexedLine {
            text: &self.source[start.byte..end_byte],
            start,
        })
    }

    fn permissive_char_offset(&self, position: &LspPosition) -> usize {
        // Preserve the editor's forgiving navigation behavior: an invalid line
        // targets EOF, an overlong column targets EOL, and a split surrogate
        // targets the scalar immediately before it.
        let Some(line) = self.line(position.line, false) else {
            return self.char_len;
        };
        let target_utf16 = position.character.get() as usize;
        let mut utf16 = 0;
        let mut characters = 0;
        for character in line.text.chars() {
            let next = utf16 + character.len_utf16();
            if next > target_utf16 {
                break;
            }
            utf16 = next;
            characters += 1;
        }
        line.start.character + characters
    }

    fn strict_offset(&self, position: &LspPosition) -> Result<TextOffset, String> {
        let Some(line) = self.line(position.line, true) else {
            return Err(format!("line {} is outside the document", position.line));
        };
        let target = position.character.get() as usize;
        let mut utf16 = 0;
        let mut characters = 0;
        for (byte, character) in line.text.char_indices() {
            if utf16 == target {
                return Ok(TextOffset {
                    byte: ByteOffset(line.start.byte + byte),
                    character: line.start.character + characters,
                });
            }
            let next = utf16 + character.len_utf16();
            if target < next {
                return Err(format!(
                    "UTF-16 column {} splits a surrogate pair on line {}",
                    position.character, position.line
                ));
            }
            utf16 = next;
            characters += 1;
        }
        if utf16 == target {
            Ok(TextOffset {
                byte: ByteOffset(line.start.byte + line.text.len()),
                character: line.start.character + characters,
            })
        } else {
            Err(format!(
                "UTF-16 column {} is outside line {}",
                position.character, position.line
            ))
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct IndexedLine<'a> {
    text: &'a str,
    start: LineStart,
}

#[derive(Debug, Clone, Copy)]
struct TextOffset {
    byte: ByteOffset,
    character: usize,
}

#[derive(Debug, Clone, Copy)]
struct ResolvedTextEdit<'a> {
    start: TextOffset,
    end: TextOffset,
    replacement: &'a str,
    replacement_chars: usize,
}

fn resolve_text_edits<'a>(
    index: &SourceIndex<'_>,
    edits: impl IntoIterator<Item = &'a LspTextEdit>,
) -> Result<Vec<ResolvedTextEdit<'a>>, String> {
    let edits = edits.into_iter();
    let mut resolved = Vec::with_capacity(edits.size_hint().0);
    for edit in edits {
        let start = index.strict_offset(&edit.range.start)?;
        let end = index.strict_offset(&edit.range.end)?;
        if start.byte > end.byte {
            return Err("an edit range ends before it starts".to_owned());
        }
        resolved.push(ResolvedTextEdit {
            start,
            end,
            replacement: &edit.new_text,
            replacement_chars: edit.new_text.chars().count(),
        });
    }

    // Stable sorting preserves the server's order for multiple insertions at
    // one position, matching sequential reverse-range replacement.
    resolved.sort_by_key(|edit| (edit.start.byte, edit.end.byte));
    if resolved
        .windows(2)
        .any(|pair| pair[1].start.byte < pair[0].end.byte)
    {
        return Err("formatting edits overlap".to_owned());
    }
    Ok(resolved)
}

fn apply_resolved_text_edits(source: &str, edits: &[ResolvedTextEdit<'_>]) -> String {
    let removed_bytes = edits
        .iter()
        .map(|edit| edit.end.byte.get() - edit.start.byte.get())
        .sum::<usize>();
    let replacement_bytes = edits
        .iter()
        .map(|edit| edit.replacement.len())
        .sum::<usize>();
    let capacity = source
        .len()
        .saturating_sub(removed_bytes)
        .saturating_add(replacement_bytes);
    let mut formatted = String::with_capacity(capacity);
    let mut source_cursor = 0;
    for edit in edits {
        formatted.push_str(&source[source_cursor..edit.start.byte.get()]);
        formatted.push_str(edit.replacement);
        source_cursor = edit.end.byte.get();
    }
    formatted.push_str(&source[source_cursor..]);
    formatted
}

fn map_char_offset(
    source: &SourceIndex<'_>,
    index: usize,
    edits: &[ResolvedTextEdit<'_>],
    mapping: CursorMapping,
) -> usize {
    let index = index.min(source.char_len);
    let mut delta = 0_isize;
    for edit in edits {
        if index < edit.start.character {
            break;
        }
        if edit.start.character == edit.end.character {
            delta += edit.replacement_chars as isize;
            continue;
        }
        if index < edit.end.character {
            let relative = index - edit.start.character;
            let mapped = match mapping {
                CursorMapping::ReplacementEnd if relative == 0 => 0,
                CursorMapping::ReplacementEnd => edit.replacement_chars,
                CursorMapping::Formatting => formatting::map_replacement_offset(
                    &source.source[edit.start.byte.get()..edit.end.byte.get()],
                    edit.replacement,
                    relative,
                    edit.end.character - edit.start.character,
                    edit.replacement_chars,
                ),
            };
            return edit.start.character.saturating_add_signed(delta) + mapped;
        }
        delta +=
            edit.replacement_chars as isize - (edit.end.character - edit.start.character) as isize;
    }
    (index as isize + delta).max(0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Independent protocol coordinates, built from complete lines rather
    /// than the index or either production offset-conversion function.
    fn protocol_boundaries(source: &str) -> Vec<(usize, LspPosition)> {
        let mut base = 0;
        let mut result = Vec::new();
        for (line, raw) in source.split('\n').enumerate() {
            let content = raw.strip_suffix('\r').unwrap_or(raw);
            for scalar in 0..=content.chars().count() {
                let column: usize = content.chars().take(scalar).map(char::len_utf16).sum();
                result.push((base + scalar, LspPosition::new(line as u32, column as u32)));
            }
            base += raw.chars().count() + 1;
        }
        result
    }

    fn short_sources() -> Vec<String> {
        const TOKENS: [&str; 6] = ["a", "😀", "文", "\u{301}", "\n", "\r\n"];
        let mut result = vec![String::new()];
        let mut generation = vec![String::new()];
        for _ in 0..3 {
            generation = generation
                .iter()
                .flat_map(|prefix| TOKENS.map(|token| format!("{prefix}{token}")))
                .collect();
            result.extend(generation.iter().cloned());
        }
        result
    }

    #[test]
    fn generated_coordinate_and_batch_edits_match_scalar_splices_and_bookmarks() {
        // Exhaustive 259 documents (at most six scalars), all legal pairs of
        // boundaries, three replacement pairs, and every selection endpoint.
        // Reverse Vec<char> splices are independent of UTF-16 indexing and
        // the production ascending edit/delta algorithm.
        for source in short_sources() {
            let original = source.chars().collect::<Vec<_>>();
            let boundaries = protocol_boundaries(&source);
            for &(scalar, position) in &boundaries {
                assert_eq!(
                    lsp_position_at_scalar(&source, ScalarOffset::new(scalar)),
                    position,
                    "source={source:?}, scalar={scalar}"
                );
            }
            for left in 0..boundaries.len() {
                for right in left..boundaries.len() {
                    let (left_scalar, left_position) = boundaries[left];
                    let (right_scalar, right_position) = boundaries[right];
                    for (prefix, suffix) in [("", "文"), ("😀", "\r\n"), ("e\u{301}", "")] {
                        let mut edits = [
                            LspTextEdit {
                                range: LspRange {
                                    start: right_position,
                                    end: boundaries.last().unwrap().1,
                                },
                                new_text: suffix.into(),
                            },
                            LspTextEdit {
                                range: LspRange {
                                    start: boundaries[0].1,
                                    end: left_position,
                                },
                                new_text: prefix.into(),
                            },
                        ];
                        if original.is_empty() {
                            edits.reverse();
                        }
                        let ranges = [
                            (0..left_scalar, prefix),
                            (right_scalar..original.len(), suffix),
                        ];
                        let mut expected = original.clone();
                        for (range, replacement) in ranges.iter().rev() {
                            expected.splice(range.clone(), replacement.chars());
                        }
                        let expected = expected.iter().collect::<String>();
                        for cursor in (0..=original.len()).chain([original.len() + 7, usize::MAX]) {
                            let offsets = [cursor, original.len().saturating_sub(cursor)];
                            let expected_offsets = offsets.map(|offset| {
                                let mut bookmark = offset.min(original.len());
                                for (range, replacement) in ranges.iter().rev() {
                                    let inserted = replacement.chars().count();
                                    if bookmark >= range.end {
                                        bookmark = bookmark - range.len() + inserted;
                                    } else if bookmark > range.start {
                                        bookmark = range.start + inserted;
                                    }
                                }
                                bookmark
                            });
                            let actual =
                                apply_text_edits(&source, &edits, offsets.map(ScalarOffset::new))
                                    .unwrap();
                            assert_eq!(actual.text, expected, "source={source:?}, edits={edits:?}");
                            assert_eq!(
                                actual.mapped_offsets.map(ScalarOffset::get),
                                expected_offsets,
                                "source={source:?}, edits={edits:?}, offsets={offsets:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn generated_invalid_utf16_endpoints_reject_the_whole_edit_batch() {
        for source in short_sources() {
            let boundaries = protocol_boundaries(&source);
            let valid = LspTextEdit {
                range: LspRange {
                    start: boundaries[0].1,
                    end: boundaries[0].1,
                },
                new_text: "valid insertion".into(),
            };
            let mut invalid = vec![LspPosition::new(u32::MAX, 0), LspPosition::new(0, u32::MAX)];
            for pair in boundaries.windows(2) {
                if pair[0].1.line == pair[1].1.line
                    && pair[1].1.character.get() - pair[0].1.character.get() == 2
                {
                    invalid.push(LspPosition::new(
                        pair[0].1.line.get(),
                        pair[0].1.character.get() + 1,
                    ));
                }
            }
            for position in invalid {
                let invalid = LspTextEdit {
                    range: LspRange {
                        start: position,
                        end: position,
                    },
                    new_text: "invalid insertion".into(),
                };
                for edits in [[valid.clone(), invalid.clone()], [invalid, valid.clone()]] {
                    assert!(
                        apply_text_edits(&source, &edits, [ScalarOffset::new(0); 2]).is_err(),
                        "source={source:?}, edits={edits:?}"
                    );
                }
            }
        }
    }

    fn position_to_char(source: &str, position: &LspPosition) -> usize {
        SourceIndex::new(source).permissive_char_offset(position)
    }

    fn edit(line: u32, start: u32, end: u32, new_text: &str) -> LspTextEdit {
        LspTextEdit {
            range: LspRange {
                start: LspPosition::new(line, start),
                end: LspPosition::new(line, end),
            },
            new_text: new_text.to_owned(),
        }
    }

    #[test]
    fn utf16_positions_map_to_editor_scalar_offsets() {
        let source = "a🦀b\nsecond";
        assert_eq!(position_to_char(source, &LspPosition::new(0, 3),), 2);
        assert_eq!(position_to_char(source, &LspPosition::new(1, 3),), 7);
    }

    #[test]
    fn editor_offsets_map_to_utf16_hover_positions() {
        let source = "a🦀b\nsecond";
        assert_eq!(
            lsp_position_at_scalar(source, ScalarOffset::new(2)),
            LspPosition::new(0, 3)
        );
        assert_eq!(
            lsp_position_at_scalar(source, ScalarOffset::new(7)),
            LspPosition::new(1, 3)
        );
        assert_eq!(
            lsp_position_at_scalar(source, ScalarOffset::new(usize::MAX)),
            LspPosition::new(1, 6)
        );
    }

    #[test]
    fn formatting_edits_are_utf16_strict_atomic_and_unicode_safe() {
        let source = "a🦀b\nsecond";
        let applied = apply_text_edits(
            source,
            &[edit(0, 1, 3, "crab")],
            ([0, 0]).map(ScalarOffset::new),
        )
        .unwrap();
        assert_eq!(applied.text, "acrabb\nsecond");

        let splits_surrogate = [edit(0, 2, 3, "")];
        assert!(
            apply_text_edits(source, &splits_surrogate, ([0, 0]).map(ScalarOffset::new)).is_err()
        );
        assert_eq!(source, "a🦀b\nsecond");
    }

    #[test]
    fn formatting_edits_map_unicode_cursor_and_selection() {
        let source = "a🦀b";
        let edits = [edit(0, 1, 1, " "), edit(0, 3, 4, "bee")];
        let applied = apply_text_edits(source, &edits, ([3, 1]).map(ScalarOffset::new)).unwrap();

        assert_eq!(applied.text, "a 🦀bee");
        assert_eq!(applied.mapped_offsets.map(ScalarOffset::get), [6, 2]);
    }

    #[test]
    fn cursor_inside_replacement_moves_to_replacement_end() {
        let applied = apply_text_edits(
            "abcd",
            &[edit(0, 0, 3, "xy")],
            ([2, 2]).map(ScalarOffset::new),
        )
        .unwrap();
        assert_eq!(applied.text, "xyd");
        assert_eq!(applied.mapped_offsets.map(ScalarOffset::get), [2, 2]);
    }

    #[test]
    fn formatting_keeps_unicode_anchors_through_wrapping_and_crlf_normalization() {
        let source = "a = f(α😀, x);\r\nnext line;\r\n";
        let formatted = "a = f(\n  α😀,\n  x\n);\nnext line;\n";
        let offset = |text: &str, needle| {
            ScalarOffset::new(text[..text.find(needle).unwrap()].chars().count())
        };
        let offsets = |text| [offset(text, "x"), offset(text, "😀")];
        let edits = [LspTextEdit {
            range: LspRange {
                start: LspPosition::new(0, 0),
                end: LspPosition::new(2, 0),
            },
            new_text: formatted.into(),
        }];
        let applied = apply_formatting_edits(source, &edits, offsets(source)).unwrap();
        assert_eq!(applied.text, formatted);
        assert_eq!(applied.mapped_offsets, offsets(formatted));
    }

    #[test]
    fn formatting_keeps_selection_endpoints_in_order_when_whitespace_shrinks() {
        let applied = apply_formatting_edits(
            "a      b",
            &[edit(0, 0, 8, "a  b")],
            [3, 4].map(ScalarOffset::new),
        )
        .unwrap();
        assert_eq!(applied.mapped_offsets.map(ScalarOffset::get), [2, 2]);
    }

    #[test]
    fn formatting_keeps_unchanged_lines_when_their_surroundings_change() {
        let source = "open,\n  keep 😀 here\nend,\n";
        let formatted = "open revised,\nmore text\n    keep 😀 here\nend revised,\n";
        let offsets = |text: &str| {
            ["keep", "😀"]
                .map(|needle| ScalarOffset::new(text[..text.find(needle).unwrap()].chars().count()))
        };
        let edits = [LspTextEdit {
            range: LspRange {
                start: LspPosition::new(0, 0),
                end: LspPosition::new(3, 0),
            },
            new_text: formatted.into(),
        }];
        let applied = apply_formatting_edits(source, &edits, offsets(source)).unwrap();
        assert_eq!(applied.text, formatted);
        assert_eq!(applied.mapped_offsets, offsets(formatted));
    }

    #[test]
    fn adjacent_unsorted_edits_preserve_document_and_server_order() {
        let edits = [
            edit(0, 4, 6, "EF"),
            edit(0, 1, 3, "BC"),
            edit(0, 0, 1, "A"),
            edit(0, 3, 3, "<"),
            edit(0, 3, 3, ">"),
        ];
        let applied = apply_text_edits("abcdef", &edits, ([0, 6]).map(ScalarOffset::new)).unwrap();
        assert_eq!(applied.text, "ABC<>dEF");
        assert_eq!(applied.mapped_offsets.map(ScalarOffset::get), [0, 8]);
    }

    #[test]
    fn overlapping_edits_reject_the_entire_batch() {
        let error = apply_text_edits(
            "abcdef",
            &[edit(0, 1, 4, "one"), edit(0, 3, 5, "two")],
            ([2, 2]).map(ScalarOffset::new),
        )
        .unwrap_err();
        assert_eq!(error, "formatting edits overlap");
    }

    #[test]
    fn crlf_end_of_line_positions_exclude_line_terminators() {
        let source = "a🦀\r\nline\r\n";
        let applied = apply_text_edits(
            source,
            &[edit(1, 4, 4, "!"), edit(0, 3, 3, "!")],
            ([2, 7]).map(ScalarOffset::new),
        )
        .unwrap();
        assert_eq!(applied.text, "a🦀!\r\nline!\r\n");
        assert!(
            apply_text_edits(
                source,
                &[edit(1, 5, 5, "!")],
                ([0, 0]).map(ScalarOffset::new)
            )
            .is_err()
        );
    }

    #[test]
    fn large_unsorted_batch_applies_atomically() {
        const LINES: usize = 4_096;
        let source = "x\n".repeat(LINES);
        let edits = (0..LINES)
            .rev()
            .map(|line| edit(line as u32, 0, 1, "xy"))
            .collect::<Vec<_>>();
        let applied = apply_text_edits(
            &source,
            &edits,
            ([0, source.chars().count()]).map(ScalarOffset::new),
        )
        .unwrap();
        assert_eq!(applied.text, "xy\n".repeat(LINES));
        assert_eq!(
            applied.mapped_offsets.map(ScalarOffset::get),
            [0, applied.text.chars().count()]
        );
    }

    #[test]
    fn scalar_offsets_map_to_tinymist_preview_positions() {
        let source = "a🦀b\nsecond";
        assert_eq!(
            scalar_position_at(source, ScalarOffset::new(2)),
            (LineIndex::new(0), ScalarColumn::new(2))
        );
        assert_eq!(
            scalar_position_at(source, ScalarOffset::new(7)),
            (LineIndex::new(1), ScalarColumn::new(3))
        );
        assert_eq!(
            scalar_position_at(source, ScalarOffset::new(usize::MAX)),
            (LineIndex::new(1), ScalarColumn::new(6))
        );
    }
}
