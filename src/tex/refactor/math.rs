//! Lexical math edits. The refactoring review owns the resulting full source.
use super::{Kind, Plan, Token, lex};
use crate::{delimiters::TexDelimiterIndex, document::DocumentKind, editor_math_guides};
use std::{collections::HashSet, ops::Range};

const LABEL_COMMENT: &str = "% ttt:label ";

fn literal_labels(source: &str, tokens: &[Token]) -> Vec<(Range<usize>, Range<usize>)> {
    let mut labels = Vec::new();
    let mut depth = 0_usize;
    for (index, token) in tokens.iter().enumerate() {
        match token.kind {
            Kind::Open => depth += 1,
            Kind::Close => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth != 0 || token.kind.word() != Some("label") {
            continue;
        }
        let open = tokens.get(index + 1).filter(|t| t.kind == Kind::Open);
        let Some(open) = open else { continue };
        let name_at = open.bytes.end;
        let Some(end) = source[name_at..].find('}').map(|offset| name_at + offset) else {
            continue;
        };
        let name = source[name_at..end].trim();
        if !name.is_empty()
            && !name.contains(|c: char| c.is_whitespace() || "{}#%\\,".contains(c))
            && !source[token.bytes.start..end].contains(['\n', '\r', '%', '#'])
        {
            let name_start =
                name_at + source[name_at..end].len() - source[name_at..end].trim_start().len();
            labels.push((
                token.bytes.start..end + 1,
                name_start..name_start + name.len(),
            ));
        }
    }
    labels
}

fn comment(label: &str, newline: &str, command: &str) -> String {
    format!("{command}{LABEL_COMMENT}{label}{newline}")
}

fn newline(source: &str) -> &'static str {
    if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

fn apply(source: &str, edits: impl IntoIterator<Item = (Range<usize>, String)>) -> String {
    let mut result = String::with_capacity(source.len());
    let mut start = 0;
    for (range, replacement) in edits {
        result.push_str(&source[start..range.start]);
        result.push_str(&replacement);
        start = range.end;
    }
    result.push_str(&source[start..]);
    result
}

pub(crate) fn comment_labels(source: &str) -> String {
    let Ok(tokens) = lex(source) else {
        return source.to_owned();
    };
    let newline = newline(source);
    apply(
        source,
        literal_labels(source, &tokens)
            .into_iter()
            .map(|(range, _)| {
                let replacement = comment(&source[range.clone()], newline, "");
                (range, replacement)
            }),
    )
}

pub(crate) fn restore_labels(source: &str) -> String {
    let ignored = crate::delimiters::tex_ignored_ranges(source);
    let mut edits = Vec::new();
    for range in ignored {
        let Some(payload) = source[range.clone()].strip_prefix(LABEL_COMMENT) else {
            continue;
        };
        let Ok(tokens) = lex(payload) else { continue };
        if literal_labels(payload, &tokens)
            .first()
            .map(|(label, _)| label.clone())
            != Some(0..payload.len())
        {
            continue;
        }
        let line_end = source[range.end..]
            .strip_prefix("\r\n")
            .map_or_else(|| usize::from(source[range.end..].starts_with('\n')), |_| 2);
        edits.push((range.start..range.end + line_end, payload.to_owned()));
    }
    apply(source, edits)
}

pub(super) fn group<'a>(
    source: &'a str,
    index: &TexDelimiterIndex,
    at: usize,
    opening: char,
) -> Option<(&'a str, usize)> {
    let rest = source.get(at..)?;
    let at = at + rest.len() - rest.trim_start().len();
    if !source[at..].starts_with(opening) {
        return None;
    }
    let [open, close] = index.pair_at(at)?;
    let closing = if opening == '[' { ']' } else { '}' };
    (open.start == at && source[close.clone()].starts_with(closing))
        .then(|| (&source[open.end..close.start], close.end))
}

pub(crate) fn arrow(source: &str, caret: usize) -> Result<Plan, String> {
    let tokens = lex(source)?;
    let index = TexDelimiterIndex::new(source);
    'arrows: for token in tokens.iter().take_while(|token| token.bytes.start <= caret) {
        let name = token.kind.word();
        if !matches!(name, Some("to" | "xrightarrow")) || !index.math_at_caret(token.bytes.start) {
            continue;
        }
        let start = token.bytes.start;
        let mut end = token.bytes.end;
        let edit = if name == Some("to") {
            let mut above = None;
            let mut below = None;
            for _ in 0..2 {
                let rest = source[end..].trim_start();
                let field = match rest.as_bytes().first() {
                    Some(b'_') if below.is_none() => &mut below,
                    Some(b'^') if above.is_none() => &mut above,
                    _ => break,
                };
                let at = source.len() - rest.len() + 1;
                let Some((body, after)) = group(source, &index, at, '{') else {
                    if caret <= at {
                        return Err("Brace the arrow's scripts before converting.".into());
                    }
                    continue 'arrows;
                };
                *field = Some(body);
                end = after;
            }
            let below = below.unwrap_or("");
            let above = above.unwrap_or("");
            // A bracket inside the subscript must remain part of its argument.
            let below = if below.contains([']', '[']) {
                format!("{{{below}}}")
            } else {
                below.to_owned()
            };
            format!(r"\xrightarrow[{below}]{{{above}}}")
        } else {
            let below = group(source, &index, end, '[').map_or("", |(body, after)| {
                end = after;
                body
            });
            let Some((above, after)) = group(source, &index, end, '{') else {
                continue;
            };
            end = after;
            format!(r"\to_{{{below}}}^{{{above}}}")
        };
        if caret > end {
            continue;
        }
        let cursor = source[..start].chars().count() + edit.chars().count();
        let prepared = crate::tex::imports::prepare_edit(
            source,
            start..end,
            &edit,
            cursor,
            &crate::tex::imports::Requirements::fragment(&edit),
        )?;
        let mut replacement = source.to_owned();
        replacement.replace_range(prepared.byte_range, &prepared.replacement);
        let cursor = replacement
            .char_indices()
            .nth(prepared.cursor)
            .map_or(replacement.len(), |(at, _)| at);
        return Ok(Plan {
            original: source.into(),
            replacement,
            selection: cursor..cursor,
            label: "Toggle arrow notation".into(),
            occurrences: 1,
        });
    }
    Err(r"Place the caret on \to or \xrightarrow in math.".into())
}

pub(crate) fn unused_labels(
    source: &str,
    references: &HashSet<&str>,
    unnumber: bool,
) -> Result<Plan, String> {
    let tokens = lex(source)?;
    let labels = literal_labels(source, &tokens);
    let index = TexDelimiterIndex::new(source);
    let mut edits = Vec::new();
    let mut count = 0;
    let newline = newline(source);
    if unnumber {
        for block in editor_math_guides::blocks(source, DocumentKind::Tex) {
            let Some([open, close]) = index.pair_at(block.range.start) else {
                continue;
            };
            let Some(name) = source[open.clone()]
                .strip_prefix(r"\begin{")
                .and_then(|name| name.strip_suffix('}'))
            else {
                continue;
            };
            if !matches!(
                name,
                "equation" | "align" | "alignat" | "gather" | "flalign" | "multline" | "eqnarray"
            ) {
                continue;
            }
            let ranges = &labels[labels.partition_point(|(label, _)| label.start < open.end)
                ..labels.partition_point(|(label, _)| label.start < close.start)];
            if ranges.is_empty() {
                continue;
            }
            let inside = tokens.partition_point(|token| token.bytes.start < open.end);
            let end = tokens.partition_point(|token| token.bytes.start < close.start);
            let body = &tokens[inside..end];
            if name == "equation" || name == "multline" {
                if ranges
                    .iter()
                    .any(|(_, key)| references.contains(&source[key.clone()]))
                    || body.iter().any(|token| token.kind.word() == Some("tag"))
                {
                    continue;
                }
                edits.push((open.end - 1..open.end - 1, "*".into()));
                edits.push((close.end - 1..close.end - 1, "*".into()));
                for (range, _) in ranges {
                    edits.push((range.clone(), comment(&source[range.clone()], newline, "")));
                    count += 1;
                }
            } else {
                let mut row_start = open.end;
                let mut row_tokens = 0;
                for (next, row_end) in body
                    .iter()
                    .enumerate()
                    .filter_map(|(at, token)| {
                        if token.kind != Kind::Symbol('\\') {
                            return None;
                        }
                        let pair = index.enclosing_pair_at(token.bytes.start)?;
                        (pair[0] == open && pair[1] == close).then_some((at, token.bytes.start))
                    })
                    .chain([(body.len(), close.start)])
                {
                    let row = &ranges[ranges.partition_point(|(range, _)| range.start < row_start)
                        ..ranges.partition_point(|(range, _)| range.start < row_end)];
                    let has_tag = body[row_tokens..next]
                        .iter()
                        .any(|token| token.kind.word() == Some("tag"));
                    let has_notag = body[row_tokens..next]
                        .iter()
                        .any(|token| matches!(token.kind.word(), Some("notag" | "nonumber")));
                    if !has_tag
                        && !row
                            .iter()
                            .any(|(_, key)| references.contains(&source[key.clone()]))
                    {
                        for (ordinal, (range, _)) in row.iter().enumerate() {
                            let suppress = if ordinal != 0 || has_notag {
                                ""
                            } else if name == "eqnarray" {
                                r"\nonumber"
                            } else {
                                r"\notag"
                            };
                            edits.push((
                                range.clone(),
                                comment(&source[range.clone()], newline, suppress),
                            ));
                            count += 1;
                        }
                    }
                    row_start = row_end;
                    row_tokens = next;
                }
            }
        }
    } else {
        for (range, key) in labels {
            if !references.contains(&source[key]) {
                let replacement = comment(&source[range.clone()], newline, "");
                edits.push((range, replacement));
                count += 1;
            }
        }
    }
    if edits.is_empty() {
        return Err("No unused labels found for this action.".into());
    }
    edits.sort_unstable_by_key(|(range, _)| (range.start, range.end));
    if edits.windows(2).any(|pair| pair[0].0.end > pair[1].0.start) {
        return Err("Overlapping math environments need manual review.".into());
    }
    let cursor = edits[0].0.start;
    let replacement = apply(source, edits);
    Ok(Plan {
        original: source.into(),
        replacement,
        selection: cursor..cursor,
        label: if unnumber {
            "Unnumber equations with unused labels"
        } else {
            "Comment out unused labels"
        }
        .into(),
        occurrences: count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_changes_unicode_scripts_in_both_directions_and_adds_amsmath() {
        let source = "\\documentclass{article}\n\\begin{document}\nα \\(A \\to^{δ}_{\\text{over}} B\\)\n\\end{document}\n";
        let caret = source.find(r"\to").unwrap() + 1;
        let result = arrow(source, caret).unwrap();
        assert!(result.preview().contains(r"\usepackage{amsmath}"));
        assert!(result.preview().contains(r"\xrightarrow[\text{over}]{δ}"));
        result.apply(source).unwrap();
        let actual = result.preview();
        let caret = actual.find(r"\xrightarrow").unwrap() + 1;
        assert!(
            arrow(actual, caret)
                .unwrap()
                .preview()
                .contains(r"\to_{\text{over}}^{δ}")
        );
    }

    #[test]
    fn unnumbering_keeps_referenced_and_tagged_rows_and_labels() {
        let source = "\\begin{align}\na &= b\\label{kept}\\\\\nc &= d\\label{unused}\\\\\ne &= f\\tag{9}\\label{tagged}\n\\end{align}";
        let plan = unused_labels(source, &HashSet::from(["kept"]), true).unwrap();
        assert!(plan.preview().contains(r"\label{kept}\\"));
        assert!(plan.preview().contains(r"\notag% ttt:label \label{unused}"));
        assert!(plan.preview().contains(r"\tag{9}\label{tagged}"));
        assert_eq!(plan.occurrences(), 1);
        assert_eq!(
            restore_labels(&comment_labels(r"x\label{greek:α}.")).as_str(),
            r"x\label{greek:α}."
        );
    }
}
