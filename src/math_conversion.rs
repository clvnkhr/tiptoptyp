//! Lossless delimiter changes; never rewrite or evaluate a formula's contents.
use crate::{document::DocumentKind, editor_math_guides};
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) range: Range<usize>,
    pub(crate) original: String,
    body: String,
    outside_punctuation: String,
    moved_punctuation_inside: bool,
    kind: DocumentKind,
    display: bool,
    pub(crate) document_key: Option<tiptoptyp_core::document::DocumentKey>,
}
impl Target {
    pub(crate) fn at(source: &str, cursor: usize, kind: DocumentKind) -> Option<Self> {
        let byte = source
            .char_indices()
            .nth(cursor)
            .map_or(source.len(), |(at, _)| at);
        let block = editor_math_guides::blocks(source, kind)
            .into_iter()
            .filter(|block| block.range.contains(&byte))
            .min_by_key(|block| block.range.len())?;
        let original = source.get(block.range.clone())?;
        let (open, close) = if original.starts_with("\\begin") {
            let end = original.find('}')? + 1;
            let name = original[..end].split_once('{')?.1.trim_end_matches('}');
            (end, format!("\\end{{{name}}}"))
        } else if original.starts_with("\\[") {
            (2, "\\]".into())
        } else if original.starts_with("\\(") {
            (2, "\\)".into())
        } else if original.starts_with("$$") {
            (2, "$$".into())
        } else if original.starts_with('$') {
            (1, "$".into())
        } else {
            return None;
        };
        let body = original.get(open..original.len().checked_sub(close.len())?)?;
        if !original.ends_with(&close) {
            return None;
        }
        let display = if kind == DocumentKind::Typst {
            typst_syntax::parse(original)
                .children()
                .find_map(|node| node.cast::<typst_syntax::ast::Equation>())
                .is_some_and(|equation| equation.block())
        } else {
            original.starts_with(r"\[")
                || original.starts_with("$$")
                || (original.starts_with(r"\begin") && close != r"\end{math}")
        };
        // Bind the punctuation to the exact same source transaction as the
        // formula. A stale context menu must not consume newly edited prose.
        let formula_end = block.range.end;
        let mut range = block.range;
        let mut body = body.to_owned();
        let mut outside_punctuation = String::new();
        if kind == DocumentKind::Tex {
            let rest = &source[range.end..];
            let next = rest.trim_start_matches([' ', '\t', '\r', '\n']);
            let gap = &rest[..rest.len() - next.len()];
            let punctuation = punctuation_prefix(next);
            if !punctuation.is_empty() && gap.bytes().filter(|&byte| byte == b'\n').count() <= 1 {
                if display {
                    outside_punctuation.push_str(punctuation);
                } else {
                    let mut trimmed = trim_tex_body(&body).to_owned();
                    trimmed.push_str(punctuation);
                    body = trimmed;
                }
                range.end += gap.len() + punctuation.len();
            }
        }
        Some(Self {
            original: source[range.clone()].into(),
            moved_punctuation_inside: !display && range.end != formula_end,
            range,
            body,
            outside_punctuation,
            kind,
            document_key: None,
            display,
        })
    }
    pub(crate) fn moves_punctuation_inside(&self) -> bool {
        self.moved_punctuation_inside
    }

    pub(crate) fn bind_document(mut self, key: tiptoptyp_core::document::DocumentKey) -> Self {
        self.document_key = Some(key);
        self
    }

    pub(crate) fn choices(&self) -> &'static [&'static str] {
        if self.kind == DocumentKind::Typst {
            &["Inline math", "Display math"]
        } else if self.display {
            &[
                r"Inline math \(...\)",
                "align",
                "align*",
                "gather",
                "gather*",
                "equation",
                "equation*",
            ]
        } else {
            &[
                r"Display math \[...\]",
                "align",
                "align*",
                "gather",
                "gather*",
                "equation",
                "equation*",
            ]
        }
    }
    /// Direct menu label when only one conversion makes sense, or `None` when
    /// the choices need a submenu. Typst has exactly two math forms, so the
    /// menu offers the other one directly instead of a one-item flyout.
    pub(crate) fn single_alternative(&self) -> Option<(&'static str, &'static str)> {
        if self.kind != DocumentKind::Typst {
            return None;
        }
        // Typst uses whitespace on both sides of the equation body, rather
        // than line breaks, to distinguish display math from inline math.
        Some(if self.display {
            ("Convert to inline math", "Inline math")
        } else {
            ("Convert to display math", "Display math")
        })
    }
    pub(crate) fn replacement(&self, choice: &str) -> Option<String> {
        if !self.choices().contains(&choice) {
            return None;
        }
        Some(if self.kind == DocumentKind::Typst {
            // A final newline may terminate a // comment. Remove padding but
            // retain that newline before putting the closing delimiter back.
            let body = self.body.trim_start().trim_end_matches([' ', '\t', '\r']);
            if choice == "Inline math" {
                format!("${body}$")
            } else {
                format!("$\n{body}{}$", if body.ends_with('\n') { "" } else { "\n" })
            }
        } else if choice.starts_with("Inline math") {
            let body = trim_tex_body(&self.body);
            let suffix = if self.display && !body.ends_with('\n') {
                body.trim_end_matches(punctuation_char).len()
            } else {
                body.len()
            };
            let (body, punctuation) = body.split_at(suffix);
            let body = crate::tex::refactor::math::comment_labels(trim_tex_body(body));
            format!(r"\({body}\){punctuation}{}", self.outside_punctuation)
        } else {
            use crate::tex::refactor::math::{comment_labels, restore_labels};
            let unnumbered = choice.ends_with('*') || choice == r"Display math \[...\]";
            let body = if unnumbered {
                comment_labels(trim_tex_body(&self.body))
            } else {
                restore_labels(trim_tex_body(&self.body))
            };
            if choice == r"Display math \[...\]" {
                format!(r"\[{body}\]{}", self.outside_punctuation)
            } else {
                format!(
                    "\\begin{{{choice}}}{body}\\end{{{choice}}}{}",
                    self.outside_punctuation
                )
            }
        })
    }
}

fn punctuation_char(ch: char) -> bool {
    matches!(
        ch,
        '.' | ',' | ';' | ':' | '!' | '?' | '…' | '，' | '。' | '；' | '：' | '！' | '？'
    )
}

fn punctuation_prefix(source: &str) -> &str {
    let end = source
        .char_indices()
        .find_map(|(at, ch)| (!punctuation_char(ch)).then_some(at))
        .unwrap_or(source.len());
    &source[..end]
}

fn trim_tex_body(body: &str) -> &str {
    let body = body.trim_start();
    let trimmed = body.trim_end();
    // A real final comment must end before the next delimiter or punctuation.
    if let Some(range) = crate::delimiters::tex_ignored_ranges(body).last()
        && body[range.clone()].starts_with('%')
        && range.end == trimmed.len()
    {
        let tail = &body[range.end..];
        if let Some(end) = tail.find('\n') {
            return &body[..range.end + end + 1];
        }
    }
    trimmed
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tex_menu_offers_the_other_delimiter_form_without_extra_parentheses() {
        for source in [r"\(x\)", "$x$", r"\begin{math}x\end{math}"] {
            let target = Target::at(source, 2, DocumentKind::Tex).unwrap();
            assert_eq!(target.choices()[0], r"Display math \[...\]", "{source}");
            assert_eq!(target.replacement(target.choices()[0]).unwrap(), r"\[x\]");
        }
        for source in [r"\[x\]", "$$x$$", r"\begin{equation}x\end{equation}"] {
            let target = Target::at(source, 2, DocumentKind::Tex).unwrap();
            assert_eq!(target.choices()[0], r"Inline math \(...\)", "{source}");
            assert_eq!(target.replacement(target.choices()[0]).unwrap(), r"\(x\)");
        }
    }

    #[test]
    fn tex_inline_to_display_moves_immediate_punctuation_into_each_display_form() {
        let source = "Before \\(α + x\\),;… after.";
        let target = Target::at(source, 10, DocumentKind::Tex).unwrap();
        for (choice, expected) in [
            (r"Display math \[...\]", r"\[α + x,;…\]"),
            ("equation", r"\begin{equation}α + x,;…\end{equation}"),
            ("align*", r"\begin{align*}α + x,;…\end{align*}"),
        ] {
            let replacement = target.replacement(choice).expect("display conversion");
            let mut converted = source.to_owned();
            converted.replace_range(target.range.clone(), &replacement);
            assert_eq!(converted, format!("Before {expected} after."));
        }
    }

    #[test]
    fn punctuation_capture_stops_at_paragraphs_quotes_brackets_and_commands() {
        for suffix in [" after", "\n\n, after", "\".", ").", r"\,", "% comment"] {
            let source = format!(r"\(α\){suffix}");
            let target = Target::at(&source, 2, DocumentKind::Tex).unwrap();
            assert_eq!(target.original, r"\(α\)");
            assert_eq!(target.replacement(target.choices()[0]).unwrap(), r"\[α\]");
            assert_eq!(&source[target.range.end..], suffix);
        }
        for (source, choice, expected) in [
            (r"\(x\)...", r"Display math \[...\]", r"\[x...\]"),
            (
                r"\begin{math}x\end{math}。",
                "equation",
                r"\begin{equation}x。\end{equation}",
            ),
            (
                "\\(x % explanation\n\\).",
                r"Display math \[...\]",
                "\\[x % explanation\n.\\]",
            ),
        ] {
            let target = Target::at(source, 2, DocumentKind::Tex).unwrap();
            assert_eq!(target.replacement(choice).unwrap(), expected);
            assert_eq!(target.range.end, source.len());
        }
    }

    #[test]
    fn display_and_typst_conversions_preserve_punctuation_outside_the_formula() {
        let target = Target::at(r"\[ x \]  .", 3, DocumentKind::Tex).unwrap();
        assert_eq!(target.original, r"\[ x \]  .");
        assert_eq!(target.replacement(target.choices()[0]).unwrap(), r"\(x\).");
        let target = Target::at("$x$.", 1, DocumentKind::Typst).unwrap();
        assert_eq!(target.original, "$x$");
    }

    #[test]
    fn tex_moves_punctuation_across_one_line_break_in_both_directions() {
        let input = "\\(   x \\)\n \t. After";
        let display = Target::at(input, 5, DocumentKind::Tex).unwrap();
        assert_eq!(
            display.replacement(display.choices()[0]).unwrap(),
            r"\[x.\]"
        );
        assert_eq!(&input[display.range.end..], " After");
        let input = "\\[\n x \t .\n\\]";
        let inline = Target::at(input, 5, DocumentKind::Tex).unwrap();
        assert_eq!(inline.replacement(inline.choices()[0]).unwrap(), r"\(x\).");
    }

    #[test]
    fn single_alternative_offers_the_other_typst_form_directly() {
        let inline = Target::at("$x$", 1, DocumentKind::Typst).expect("inline Typst math");
        assert_eq!(
            inline.single_alternative(),
            Some(("Convert to display math", "Display math"))
        );
        let display = Target::at("$\nx\n$", 2, DocumentKind::Typst).expect("display Typst math");
        assert_eq!(
            display.single_alternative(),
            Some(("Convert to inline math", "Inline math"))
        );
        let tex = Target::at("\\[ x \\]", 2, DocumentKind::Tex).expect("TeX math");
        assert_eq!(tex.single_alternative(), None);
    }
    #[test]
    fn typst_conversion_matches_parsed_equation_mode() {
        use typst_syntax::ast::Equation;
        for (source, display) in [
            ("$x$", false),
            ("$ x $", true),
            ("$\tx\t$", true),
            ("$x\n+ y$", false),
            ("$\nx + y\n$", true),
            ("$ x$", false),
            ("$x $", false),
        ] {
            let parsed = typst_syntax::parse(source);
            let equation = parsed
                .children()
                .find_map(|node| node.cast::<Equation>())
                .unwrap();
            assert_eq!(equation.block(), display, "fixture {source:?}");
            let target = Target::at(source, 1, DocumentKind::Typst).unwrap();
            let (label, choice) = target.single_alternative().unwrap();
            assert_eq!(
                choice,
                if display {
                    "Inline math"
                } else {
                    "Display math"
                },
                "{source:?}"
            );
            assert_eq!(
                label,
                if display {
                    "Convert to inline math"
                } else {
                    "Convert to display math"
                }
            );
            let replacement = target.replacement(choice).unwrap();
            let reparsed = typst_syntax::parse(&replacement);
            let converted = reparsed
                .children()
                .find_map(|node| node.cast::<Equation>())
                .unwrap();
            assert_ne!(
                converted.block(),
                display,
                "conversion did not change mode: {replacement:?}"
            );
        }
    }

    #[test]
    fn starring_comments_labels_and_numbering_restores_them() {
        let input = r"\begin{equation}x=1\label{eq:α}\end{equation}";
        let target = Target::at(input, 20, DocumentKind::Tex).unwrap();
        let starred = target.replacement("equation*").unwrap();
        assert!(starred.contains("% ttt:label \\label{eq:α}\n"));
        let target = Target::at(&starred, 20, DocumentKind::Tex).unwrap();
        assert_eq!(target.replacement("equation").as_deref(), Some(input));
    }

    #[test]
    fn tex_conversion_keeps_newlines_that_terminate_comments() {
        let source = "\\[\nx % explanation\n\\]";
        let target = Target::at(source, 4, DocumentKind::Tex).unwrap();
        assert_eq!(
            target.replacement(target.choices()[0]).unwrap(),
            "\\(x % explanation\n\\)"
        );
    }
    #[test]
    fn typst_inline_conversion_keeps_its_closing_delimiter_out_of_comments() {
        let source = "$\nx // explanation\n$";
        let target = Target::at(source, 4, DocumentKind::Typst).unwrap();
        let converted = target.replacement("Inline math").unwrap();
        assert_eq!(converted, "$x // explanation\n$");
        assert!(
            typst_syntax::parse(&converted)
                .errors_and_warnings()
                .0
                .is_empty()
        );
        assert!(Target::at(&converted, 1, DocumentKind::Typst).is_some());
    }
    #[test]
    fn formula_contents_survive_all_delimiters() {
        for (source, kind) in [
            ("before $ x + α $ after", DocumentKind::Typst),
            ("before \\[ x + \\text{α} \\] after", DocumentKind::Tex),
        ] {
            let target = Target::at(source, 12, kind).unwrap();
            for choice in target.choices() {
                let replacement = target.replacement(choice).unwrap();
                let converted = Target::at(&replacement, 1, kind).unwrap();
                assert_eq!(converted.body.trim(), target.body.trim());
            }
        }
    }
    #[test]
    fn ignores_comments_escapes_and_unclosed_tex() {
        for source in ["% $x$", "\\$x\\$", "\\[x", "\\begin{align}x"] {
            assert!(
                Target::at(source, 3, DocumentKind::Tex).is_none(),
                "{source}"
            );
        }
    }
}
