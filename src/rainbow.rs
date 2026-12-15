//! Bracket families, nesting, and palettes, independent of editor/window state.
use std::ops::Range;

use eframe::egui::{
    Color32,
    text::{ByteIndex, LayoutJob, LayoutSection},
};
use serde::{Deserialize, Serialize};
use typst_syntax::{LinkedNode, SyntaxKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BracketFamily {
    Round,
    Square,
    Curly,
    Mixed,
}
impl BracketFamily {
    pub(crate) const ALL: [Self; 4] = [Self::Round, Self::Square, Self::Curly, Self::Mixed];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Round => "()",
            Self::Square => "[]",
            Self::Curly => "{}",
            Self::Mixed => "mixed",
        }
    }
    fn of(open: &str, close: &str) -> Option<Self> {
        Some(match (open, close) {
            ("(", ")") => Self::Round,
            ("[", "]") => Self::Square,
            ("{", "}") => Self::Curly,
            ("(" | "[" | "{", ")" | "]" | "}") => Self::Mixed,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum BracketPalette {
    Spectrum,
    Forest,
    Sunset,
    Orchid,
}
impl BracketPalette {
    pub(crate) const ALL: [Self; 4] = [Self::Spectrum, Self::Forest, Self::Sunset, Self::Orchid];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Spectrum => "Spectrum",
            Self::Forest => "Forest",
            Self::Sunset => "Sunset",
            Self::Orchid => "Orchid",
        }
    }
    pub(crate) fn colors(self, dark: bool) -> [Color32; 4] {
        let hex = match (self, dark) {
            (Self::Spectrum, false) => [0x956000, 0x005fbb, 0xa62380, 0x00756a],
            (Self::Spectrum, true) => [0xf6c65b, 0x79bcff, 0xf29bd4, 0x67d6c3],
            (Self::Forest, false) => [0x197348, 0x007881, 0x526c00, 0x286298],
            (Self::Forest, true) => [0x86d99f, 0x6dd3dd, 0xc4d772, 0x8cbfe9],
            (Self::Sunset, false) => [0xb04b10, 0xac3158, 0x8c6120, 0x974f85],
            (Self::Sunset, true) => [0xffac73, 0xf58da7, 0xeacd80, 0xe9a0cf],
            (Self::Orchid, false) => [0x7950b6, 0x9e376b, 0x405bb2, 0x875186],
            (Self::Orchid, true) => [0xc6a5f5, 0xf3a0c8, 0xabb5ff, 0xd7a2d5],
        };
        hex.map(|hex| Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RainbowBrackets {
    pub(crate) enabled: bool,
    pub(crate) palettes: [BracketPalette; 4],
}
impl Default for RainbowBrackets {
    fn default() -> Self {
        Self {
            enabled: true,
            palettes: BracketPalette::ALL,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct BracketSpan {
    bytes: Range<usize>,
    family: BracketFamily,
    depth: usize,
}

fn spans(root: LinkedNode<'_>) -> Vec<BracketSpan> {
    fn walk(
        node: &typst_syntax::SyntaxNode,
        offset: usize,
        mut depth: [usize; 4],
        out: &mut Vec<BracketSpan>,
    ) {
        let mut children = node.children();
        if let (Some(first), Some(last)) = (children.next(), children.next_back())
            && !first.diagnosis().errors
            && !last.diagnosis().errors
            && (node.kind() == SyntaxKind::MathDelimited
                || matches!(
                    (first.kind(), last.kind()),
                    (SyntaxKind::LeftParen, SyntaxKind::RightParen)
                        | (SyntaxKind::LeftBracket, SyntaxKind::RightBracket)
                        | (SyntaxKind::LeftBrace, SyntaxKind::RightBrace)
                ))
            && let Some(family) = BracketFamily::of(first.leaf_text(), last.leaf_text())
        {
            let end = offset + node.len();
            for bytes in [offset..offset + first.len(), end - last.len()..end] {
                out.push(BracketSpan {
                    bytes,
                    family,
                    depth: depth[family as usize],
                });
            }
            depth[family as usize] += 1;
        }
        let mut start = offset;
        for child in node.children() {
            if child.children().len() > 0 {
                walk(child, start, depth, out);
            }
            start += child.len();
        }
    }
    let mut result = Vec::new();
    walk(root.get(), root.offset(), [0; 4], &mut result);
    result.sort_unstable_by_key(|span| span.bytes.start);
    result
}

/// Called only when the highlighter's text/style cache misses. Preserve every
/// byte and every non-color property, including user syntax decorations.
pub(crate) fn apply(
    job: &mut LayoutJob,
    root: LinkedNode<'_>,
    settings: RainbowBrackets,
    dark: bool,
) {
    if !settings.enabled {
        return;
    }
    apply_spans(job, spans(root), settings, dark);
}

/// TeX uses the same palettes with its own comment/literal-aware paired index.
/// The caller invokes this only on a source/style cache miss.
pub(crate) fn apply_tex(
    job: &mut LayoutJob,
    index: &crate::delimiters::TexDelimiterIndex,
    settings: RainbowBrackets,
    dark: bool,
) {
    if !settings.enabled {
        return;
    }
    let brackets = index
        .brackets()
        .map(|(bytes, family, depth)| BracketSpan {
            bytes,
            family,
            depth,
        })
        .collect();
    apply_spans(job, brackets, settings, dark);
}

fn apply_spans(
    job: &mut LayoutJob,
    brackets: Vec<BracketSpan>,
    settings: RainbowBrackets,
    dark: bool,
) {
    color_spans(
        job,
        &brackets,
        |bracket| &bracket.bytes,
        |bracket| {
            let colors = settings.palettes[bracket.family as usize].colors(dark);
            colors[bracket.depth % colors.len()]
        },
    );
}

/// Apply ordered, disjoint byte ranges without changing spacing or losing
/// other syntax attributes, even for tokens crossing a section boundary.
pub(crate) fn color_spans<T>(
    job: &mut LayoutJob,
    spans: &[T],
    bytes: impl Fn(&T) -> &Range<usize>,
    color: impl Fn(&T) -> Color32,
) {
    if spans.is_empty() {
        return;
    }
    let mut current = 0;
    let mut sections = Vec::with_capacity(job.sections.len() + spans.len() * 2);
    for section in std::mem::take(&mut job.sections) {
        let start = section.byte_range.start.0;
        let end = section.byte_range.end.0;
        let mut cursor = start;
        while current < spans.len() && bytes(&spans[current]).end <= start {
            current += 1;
        }
        for span in spans[current..]
            .iter()
            .take_while(|span| bytes(span).start < end)
        {
            let left = bytes(span).start.max(cursor);
            let right = bytes(span).end.min(end);
            if left >= right {
                continue;
            }
            if cursor < left {
                let mut prefix = section.clone();
                prefix.byte_range = ByteIndex(cursor)..ByteIndex(left);
                prefix.leading_space = if cursor == start {
                    section.leading_space
                } else {
                    0.0
                };
                sections.push(prefix);
            }
            let mut format = section.format.clone();
            format.color = color(span);
            sections.push(LayoutSection {
                leading_space: if left == start {
                    section.leading_space
                } else {
                    0.0
                },
                byte_range: ByteIndex(left)..ByteIndex(right),
                format,
            });
            cursor = right;
        }
        if cursor < end {
            sections.push(LayoutSection {
                leading_space: if cursor == start {
                    section.leading_space
                } else {
                    0.0
                },
                byte_range: ByteIndex(cursor)..ByteIndex(end),
                format: section.format,
            });
        }
    }
    job.sections = sections;
}

/// JSON delimiters outside strings, including temporarily incomplete edits.
pub(crate) fn apply_json(job: &mut LayoutJob, settings: RainbowBrackets, dark: bool) {
    if !settings.enabled {
        return;
    }
    let mut quoted = false;
    let mut escaped = false;
    let mut depth = [0usize; 4];
    let mut brackets = Vec::new();
    for (i, ch) in job.text.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                quoted = false;
            }
            continue;
        }
        if ch == '"' {
            quoted = true;
            continue;
        }
        let (family, opening) = match ch {
            '{' => (BracketFamily::Curly, true),
            '}' => (BracketFamily::Curly, false),
            '[' => (BracketFamily::Square, true),
            ']' => (BracketFamily::Square, false),
            _ => continue,
        };
        let d = &mut depth[family as usize];
        if !opening {
            *d = d.saturating_sub(1);
        }
        brackets.push(BracketSpan {
            bytes: i..i + 1,
            family,
            depth: *d,
        });
        if opening {
            *d += 1;
        }
    }
    apply_spans(job, brackets, settings, dark);
}

#[cfg(test)]
mod tests {
    use super::*;
    use typst_syntax::Source;

    #[test]
    fn json_rainbow_preserves_unicode_and_ignores_quoted_delimiters() {
        let text = r#"{"x":"ʟ [ \" {", "nested":[{}]}"#;
        let mut job = LayoutJob::simple(
            text.into(),
            eframe::egui::FontId::monospace(14.0),
            eframe::egui::Color32::WHITE,
            f32::INFINITY,
        );
        apply_json(&mut job, RainbowBrackets::default(), false);
        assert_eq!(job.text, text);
        let mut end = 0;
        for section in &job.sections {
            assert_eq!(section.byte_range.start.0, end);
            end = section.byte_range.end.0;
            let part = &text[section.byte_range.start.0..end];
            if section.format.color != eframe::egui::Color32::WHITE {
                assert!(matches!(part, "{" | "}" | "[" | "]"));
                assert!(!text[..section.byte_range.start.0].ends_with("ʟ "));
            }
        }
        assert_eq!(end, text.len());
        let colored = job
            .sections
            .iter()
            .filter(|s| s.format.color != eframe::egui::Color32::WHITE)
            .count();
        assert_eq!(colored, 6);
    }

    #[test]
    fn family_labels_are_compact_for_settings_rows() {
        assert_eq!(BracketFamily::Round.label(), "()");
        assert_eq!(BracketFamily::Square.label(), "[]");
        assert_eq!(BracketFamily::Curly.label(), "{}");
        assert_eq!(BracketFamily::Mixed.label(), "mixed");
    }

    #[test]
    fn families_cycle_independently_and_siblings_keep_their_depth() {
        let source = Source::detached("#let x = (1, (2), { (3, [body]) })\n$ (a + (b]) ] $");
        let spans = spans(LinkedNode::new(source.root()));
        let opens: Vec<_> = spans
            .iter()
            .filter(|s| "([{".contains(&source.text()[s.bytes.clone()]))
            .map(|s| (s.family, s.depth))
            .collect();
        assert_eq!(
            opens,
            vec![
                (BracketFamily::Round, 0),
                (BracketFamily::Round, 1),
                (BracketFamily::Curly, 0),
                (BracketFamily::Round, 1),
                (BracketFamily::Square, 0),
                (BracketFamily::Round, 0),
                (BracketFamily::Mixed, 0)
            ]
        );
        let source = Source::detached("#text[outer #text[mid #text[inner]]]");
        let squares = super::spans(LinkedNode::new(source.root()));
        assert_eq!(
            squares
                .iter()
                .map(|span| (span.family, span.depth))
                .collect::<Vec<_>>(),
            vec![
                (BracketFamily::Square, 0),
                (BracketFamily::Square, 1),
                (BracketFamily::Square, 2),
                (BracketFamily::Square, 2),
                (BracketFamily::Square, 1),
                (BracketFamily::Square, 0),
            ]
        );
    }

    #[test]
    fn excludes_literals_comments_raw_escapes_and_unclosed_brackets() {
        for text in [
            "plain (prose)",
            "// [comment]",
            "#let x = \"(str)\"",
            "`{raw}`",
            "\\[escaped\\]",
            "#let x = (unclosed",
        ] {
            assert!(
                spans(LinkedNode::new(Source::detached(text).root())).is_empty(),
                "{text}"
            );
        }
    }

    #[test]
    fn tex_rainbow_preserves_utf8_sections_and_non_color_decoration() {
        let text = "\\textbf{α (x [y])} $\\left\\{z\\right\\}$ % {ignored}\n\\verb|[raw]|";
        let mut job = LayoutJob::default();
        let original = eframe::egui::TextFormat {
            color: Color32::WHITE,
            italics: true,
            underline: eframe::egui::Stroke::new(1.0, Color32::RED),
            ..Default::default()
        };
        job.append(text, 3.0, original.clone());
        let index = crate::delimiters::TexDelimiterIndex::new(&job.text);
        apply_tex(&mut job, &index, RainbowBrackets::default(), false);
        assert_eq!(job.text, text);
        assert_eq!(job.sections.first().unwrap().leading_space, 3.0);
        let mut end = 0;
        let mut colored = Vec::new();
        for section in &job.sections {
            assert_eq!(section.byte_range.start.0, end);
            end = section.byte_range.end.0;
            assert!(text.is_char_boundary(end));
            let mut expected = original.clone();
            expected.color = section.format.color;
            assert_eq!(section.format, expected);
            if section.format.color != original.color {
                colored.push(text[section.byte_range.start.0..end].to_owned());
            }
        }
        assert_eq!(end, text.len());
        assert_eq!(colored, ["{", "(", "[", "]", ")", "}", "\\{", "\\}"]);
    }

    #[test]
    fn tex_environment_rainbow_colors_whole_tokens_with_nested_depth_and_literal_outer_markers() {
        let source = "λ \\begin{document}\\begin{quote}Text\\end{quote}\\end{document}\n\\begin{verbatim}{[fake]}\\begin{fake}\\end{fake}\\end{verbatim}";
        let mut job = LayoutJob::simple(
            source.into(),
            eframe::egui::FontId::monospace(14.0),
            Color32::WHITE,
            f32::INFINITY,
        );
        let settings = RainbowBrackets::default();
        let index = crate::delimiters::TexDelimiterIndex::new(&job.text);
        apply_tex(&mut job, &index, settings, false);
        let colored: Vec<_> = job
            .sections
            .iter()
            .filter(|section| section.format.color != Color32::WHITE)
            .map(|section| {
                (
                    &source[section.byte_range.start.0..section.byte_range.end.0],
                    section.format.color,
                )
            })
            .collect();
        let palette = settings.palettes[BracketFamily::Curly as usize].colors(false);
        assert_eq!(
            colored,
            [
                ("\\begin{document}", palette[0]),
                ("\\begin{quote}", palette[1]),
                ("\\end{quote}", palette[1]),
                ("\\end{document}", palette[0]),
                ("\\begin{verbatim}", palette[0]),
                ("\\end{verbatim}", palette[0]),
            ]
        );
        assert_eq!(job.text, source);
        assert_eq!(
            job.sections
                .iter()
                .map(|section| section.byte_range.end.0 - section.byte_range.start.0)
                .sum::<usize>(),
            source.len()
        );
    }
}
