//! Project a formatter's whitespace changes onto the user's line/column policy.
//! Never synthesize a token. For a structural edit the formatter owns the result.
use super::settings::TexSettings;
use std::borrow::Cow;
use tiptoptyp_core::text::{LspTextEdit, ScalarOffset, apply_text_edits};

pub(crate) fn alignment_candidate(source: &str) -> bool {
    source.contains(r"\[") || source.contains(r"\begin{")
}

pub(crate) fn apply<'a>(
    source: &str,
    edits: &'a [LspTextEdit],
    settings: &TexSettings,
) -> Result<Cow<'a, [LspTextEdit]>, String> {
    let alignment = alignment_candidate(source);
    if !alignment
        && (edits.is_empty()
            || (!settings.preserve_line_breaks
                && (settings.align_ampersands || !source.contains('&'))))
    {
        return Ok(Cow::Borrowed(edits));
    }
    let output = if edits.is_empty() {
        Cow::Borrowed(source)
    } else {
        Cow::Owned(apply_text_edits(source, edits, [ScalarOffset::new(0); 2])?.text)
    };
    if !edits.is_empty()
        && !source
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .eq(output.chars().filter(|c| !c.is_ascii_whitespace()))
    {
        return Ok(Cow::Borrowed(edits));
    }
    let projected = (!edits.is_empty())
        .then(|| {
            preserve(
                source,
                &output,
                settings.preserve_line_breaks,
                !settings.align_ampersands,
            )
        })
        .flatten();
    let text = projected.as_deref().unwrap_or(&output);
    let aligned = alignment.then(|| align(text, settings)).flatten();
    if let Some(result) = aligned.as_ref().or(projected.as_ref()) {
        return Ok(Cow::Owned(super::minimal_edits(source, result)));
    }
    Ok(Cow::Borrowed(edits))
}

fn preserve(source: &str, formatted: &str, lines: bool, amp: bool) -> Option<String> {
    // Compare non-whitespace scalars in lockstep. A changed command, comment,
    // or other structural rewrite cannot shift the correspondence of later gaps.
    let original = source
        .char_indices()
        .filter(|(_, c)| !c.is_ascii_whitespace());
    let mut output = formatted
        .char_indices()
        .filter(|(_, c)| !c.is_ascii_whitespace());
    let index =
        (amp && source.contains('&')).then(|| crate::delimiters::TexDelimiterIndex::new(source));
    let (mut a, mut b, mut copied) = (0, 0, 0);
    let mut result = String::new();
    let mut after_amp = false;
    for (i, ch) in original {
        let (j, other) = output.next()?;
        if ch != other {
            return None;
        }
        let before = &source[a..i];
        let after = &formatted[b..j];
        let is_amp = ch == '&'
            && index.as_ref().is_some_and(|index| {
                !index.ignored_at(i)
                    && !index.math_at_caret(i)
                    && source[..i]
                        .bytes()
                        .rev()
                        .take_while(|b| *b == b'\\')
                        .count()
                        .is_multiple_of(2)
            });
        if a != 0 && before != after {
            let authored = before.bytes().filter(|&b| b == b'\n').count();
            let generated = after.bytes().filter(|&b| b == b'\n').count();
            if (lines && authored != generated)
                || ((is_amp || after_amp) && authored == 0 && generated == 0)
            {
                result.push_str(&formatted[copied..b]);
                result.push_str(before);
                copied = j;
            }
        }
        after_amp = is_amp;
        a = i + ch.len_utf8();
        b = j + ch.len_utf8();
    }
    if output.next().is_some() || copied == 0 {
        return None;
    }
    result.push_str(&formatted[copied..]);
    Some(result)
}

/// Operate on complete, paired environments only. Braced payloads, nested
/// layouts and comment/literal contents never supply row or cell delimiters.
fn align(text: &str, settings: &TexSettings) -> Option<String> {
    let index = crate::delimiters::TexDelimiterIndex::new(text);
    let mut copied = 0;
    let mut result = String::new();
    for (at, _) in text.match_indices('\\') {
        if at < copied
            || !(text[at..].starts_with(r"\[")
                || (text[at..].starts_with(r"\begin{") && index.environment_start_at(at)))
        {
            continue;
        }
        let Some([open, close]) = index.pair_at(at) else {
            continue;
        };
        if open.start != at {
            continue;
        }
        let name = text[open.clone()]
            .trim_start_matches(r"\begin{")
            .trim_end_matches('}')
            .trim_end_matches('*');
        let equations = matches!(
            name,
            r"\["
                | "equation"
                | "multline"
                | "gather"
                | "gathered"
                | "align"
                | "aligned"
                | "flalign"
                | "split"
                | "alignat"
                | "alignedat"
        );
        if !equations
            && !matches!(
                name,
                "array"
                    | "tabular"
                    | "tabularx"
                    | "longtable"
                    | "cases"
                    | "matrix"
                    | "pmatrix"
                    | "bmatrix"
                    | "vmatrix"
                    | "Bmatrix"
                    | "Vmatrix"
                    | "smallmatrix"
            )
        {
            continue;
        }
        let Some(body) = after_layout_arguments(&text[open.end..close.start], name) else {
            continue;
        };
        if body.contains(r"\begin{") {
            continue;
        }
        let indent = text[..at].rsplit('\n').next().unwrap();
        let base = indent.len() - indent.trim_start_matches([' ', '\t']).len();
        let width = settings
            .badness_configuration
            .get("indentWidth")
            .and_then(|n| n.as_u64())
            .unwrap_or(2)
            .clamp(1, 16) as usize;
        let continuation = format!("{}{}", &indent[..base], " ".repeat(2 * width));
        let Some(replacement) = format_rows(body, equations, &continuation, settings) else {
            continue;
        };
        if replacement != body {
            result.push_str(&text[copied..close.start - body.len()]);
            result.push_str(&replacement);
            copied = close.start;
        }
    }
    if copied == 0 {
        return None;
    }
    result.push_str(&text[copied..]);
    Some(result)
}

// Position and pair-count parameters are not part of the first cell.
// Unrecognized or incomplete layout arguments belong to the formatter.
fn after_layout_arguments<'a>(mut body: &'a str, name: &str) -> Option<&'a str> {
    if matches!(name, "aligned" | "alignedat")
        && let Some(rest) = body.trim_start().strip_prefix('[')
    {
        let (position, tail) = rest.split_once(']')?;
        if !matches!(position.trim(), "b" | "c" | "t") {
            return None;
        }
        body = tail;
    }
    if matches!(name, "alignat" | "alignedat") {
        let (count, tail) = body.trim_start().strip_prefix('{')?.split_once('}')?;
        count.trim().parse::<u32>().ok()?;
        body = tail;
    }
    Some(body)
}

// Recognize top-level continuation operators only. A control word must
// match in full, and scripts, parenthesized terms and grouped text are opaque.
fn operators(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut depth = 0usize;
    let mut found = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let mut end = at + c.len_utf8();
        match c {
            '(' | '[' | '{' => {
                depth += 1;
                continue;
            }
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                continue;
            }
            '\\' => {
                let Some((_, first)) = chars.next() else {
                    break;
                };
                if !first.is_ascii_alphabetic() {
                    continue;
                }
                end += 1;
                while chars.next_if(|(_, ch)| ch.is_ascii_alphabetic()).is_some() {
                    end += 1;
                }
                if !matches!(
                    &text[at + 1..end],
                    "le" | "leq"
                        | "leqslant"
                        | "ge"
                        | "geq"
                        | "geqslant"
                        | "lesssim"
                        | "gtrsim"
                        | "lessapprox"
                        | "gtrapprox"
                        | "ll"
                        | "gg"
                        | "ne"
                        | "neq"
                        | "sim"
                        | "simeq"
                        | "approx"
                        | "asymp"
                        | "equiv"
                        | "cong"
                        | "propto"
                        | "coloneqq"
                        | "coloneq"
                        | "in"
                        | "notin"
                        | "subset"
                        | "subseteq"
                        | "supset"
                        | "supseteq"
                        | "to"
                        | "mapsto"
                        | "implies"
                        | "iff"
                        | "Rightarrow"
                        | "Leftrightarrow"
                        | "pm"
                        | "mp"
                        | "times"
                        | "cdot"
                        | "cup"
                        | "cap"
                ) {
                    continue;
                }
            }
            '=' | '<' | '>' | '+' | '-' | '≤' | '≥' | '≈' | '≠' => {}
            _ => continue,
        }
        if depth == 0 && !text[..at].trim_end().ends_with(['^', '_', '\\']) {
            found.push(at..end);
        }
    }
    found
}

fn align_operator_lines(text: &str, indent: &str, newline: &str, limit: u16) -> Option<String> {
    let content = text.trim();
    if !content.contains('\n') || content.lines().any(|l| l.trim().is_empty()) {
        return None;
    }
    let at_boundary = |at: usize| text[..at].trim_end_matches([' ', '\t']).ends_with('\n');
    let mut anchors = Vec::new();
    let mut first = None;
    for op in operators(text) {
        let before = text[..op.start].trim_end();
        if before.is_empty() {
            continue;
        }
        let line_start = at_boundary(op.start);
        let line_end = text[op.end..]
            .trim_start_matches([' ', '\t', '\r'])
            .starts_with('\n');
        // An infix sign inside an operand (r - 1, x+y) never starts a new line.
        let relation = !matches!(
            &text[op.clone()],
            "+" | "-" | r"\pm" | r"\mp" | r"\times" | r"\cdot"
        );
        if line_start || line_end {
            if let Some(first) = first.take() {
                anchors.push(first);
            }
            anchors.push(op);
        } else if relation && first.is_none() && anchors.is_empty() {
            first = Some(op);
        }
    }
    let head = anchors.first()?;
    let lhs = text[..head.start].trim_end();
    let line = lhs.rsplit('\n').next()?;
    let hanging = line.trim().chars().count() >= usize::from(limit) || lhs.trim().contains('\n');
    let continuation = if hanging {
        indent.into()
    } else {
        " ".repeat(line.chars().count() + 1)
    };
    let mut result = String::with_capacity(text.len());
    let mut copied = 0;
    for (i, op) in anchors.into_iter().enumerate() {
        result.push_str(text[copied..op.start].trim_ascii_end());
        if i > 0 || hanging {
            result.push_str(newline);
            result.push_str(&continuation);
        } else {
            result.push(' ');
        }
        result.push_str(&text[op.clone()]);
        let rest = &text[op.end..];
        let rhs = rest.trim_ascii_start();
        if rhs.is_empty() {
            result.push_str(rest);
            return Some(result);
        }
        // Keep a separator after control words and remove alignment padding.
        if rhs.len() != rest.len() {
            result.push(' ');
        }
        copied = text.len() - rhs.len();
    }
    result.push_str(&text[copied..]);
    Some(result)
}

struct Row<'a> {
    text: &'a str,
    amp: Option<usize>,
    protected: bool,
    ending: &'a str,
}

fn format_rows(
    body: &str,
    equations: bool,
    indent: &str,
    settings: &TexSettings,
) -> Option<String> {
    let mut rows = Vec::new();
    let mut ignored = crate::delimiters::tex_ignored_ranges(body)
        .into_iter()
        .peekable();
    let mut depth = 0usize;
    let mut start = 0;
    let mut at = 0;
    let mut amp = None;
    let mut protected = false;
    let bytes = body.as_bytes();
    while at < bytes.len() {
        if ignored.peek().is_some_and(|range| range.start == at) {
            at = ignored.next()?.end;
            protected = true;
            continue;
        }
        match bytes[at] {
            b'{' => depth += 1,
            b'}' => depth = depth.checked_sub(1)?,
            b'&' if depth == 0 && amp.is_none() => amp = Some(at - start),
            b'\\' if depth == 0 && bytes.get(at + 1) == Some(&b'\\') => {
                let mut end = at + 2;
                if bytes.get(end) == Some(&b'*') {
                    end += 1;
                }
                if bytes.get(end) == Some(&b'[') {
                    end += body[end..].find(']')? + 1;
                }
                rows.push(Row {
                    text: &body[start..at],
                    amp,
                    protected,
                    ending: &body[at..end],
                });
                amp = None;
                protected = false;
                start = end;
                at = end;
                continue;
            }
            b'\\' => at += 1,
            _ => {}
        }
        at += 1;
    }
    if depth != 0 {
        return None;
    }
    rows.push(Row {
        text: &body[start..],
        amp,
        protected,
        ending: "",
    });
    let hanging = equations
        && rows.iter().any(|row| {
            if !row.protected
                && row.amp.is_none()
                && row.text.trim_start().starts_with(r"\MoveEqLeft")
            {
                // Badness pads subsequent empty cells out to the *entire*
                // unaligned row, even when that row spans many source lines.
                return row.text.trim().chars().count()
                    >= usize::from(settings.align_first_column_limit);
            }
            row.amp.is_some_and(|amp| {
                let lhs = row.text[..amp].trim_end();
                let line = lhs.rsplit('\n').next().unwrap_or("").trim();
                !row.protected
                    && !line.starts_with(r"\label{")
                    && line.chars().count() >= usize::from(settings.align_first_column_limit)
            })
        });
    let newline = if body.contains("\r\n") { "\r\n" } else { "\n" };
    let mut result = String::with_capacity(body.len());
    for row in rows {
        if hanging
            && !row.protected
            && let Some(amp) = row.amp
        {
            let lhs = row.text[..amp].trim_end_matches([' ', '\t']);
            result.push_str(lhs);
            if !lhs.ends_with('\n') && (!lhs.is_empty() || !result.is_empty()) {
                result.push_str(newline);
            }
            result.push_str(indent);
            result.push('&');
            let rhs = &row.text[amp + 1..];
            let content = rhs.trim_end_matches([' ', '\t', '\r', '\n']);
            // Join formatter wraps within one aligned math row. Leave blank
            // paragraphs and comment-terminated lines alone.
            if content.lines().skip(1).any(|line| line.trim().is_empty()) {
                result.push_str(content);
            } else {
                for line in content
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                {
                    result.push(' ');
                    result.push_str(line);
                }
            }
            result.push_str(&rhs[content.len()..]);
        } else if equations
            && row.amp.is_none()
            && !row.protected
            && let Some(aligned) =
                align_operator_lines(row.text, indent, newline, settings.align_first_column_limit)
        {
            result.push_str(&aligned);
        } else {
            result.push_str(row.text);
        }
        if !row.ending.is_empty() {
            if !settings.align_row_breaks
                && row.text.ends_with([' ', '\t'])
                && !row.text.trim().is_empty()
            {
                let trimmed = result.trim_end_matches([' ', '\t']);
                if !trimmed.ends_with('\n') {
                    result.truncate(trimmed.len());
                    result.push(' ');
                }
            }
            result.push_str(row.ending);
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn formatted(source: &str, provider: &str, settings: &TexSettings) -> String {
        let edits = super::super::minimal_edits(source, provider);
        let edits = apply(source, &edits, settings).unwrap();
        apply_text_edits(source, &edits, [ScalarOffset::new(0); 2])
            .unwrap()
            .text
    }

    #[test]
    fn display_math_uses_the_same_hanging_indent_for_long_binary_operands() {
        let source = r"  \[
    \begin{aligned}
      \MoveEqLeft\int_0^\infty
          \norm{\la\nabla\ra^{1/p}\nabla_xF}_{L^2}^2\,dy =
          \int_{\mathbb R^2} |\xi|^2\la\xi\ra^{2/p-2} |\widehat
          f(\xi)|^2 \left( \int_0^\infty e^{-2y\la\xi\ra}\,dy
          \right)d\xi
          \\
                                       & = \frac12\int_{\mathbb R^2} |\xi|^2\la\xi\ra^{2/p-3}
          |\widehat f(\xi)|^2\,d\xi \leq \frac12\int_{\mathbb R^2}
          \la\xi\ra^{-1+2/p} |\widehat f(\xi)|^2\,d\xi =
          \frac12\norm{f}_{H^{-1/2+1/p}}^2.
    \end{aligned}
  \]
\[
  \norm{\mathcal T f}_{L^r} \lesssim (r - 1)\norm{f}_{L^r}
                            \leq     r\norm{f}_{L^r}, \qquad r
                            \geq     4,
\]";
        let expected = r"\[
  \norm{\mathcal T f}_{L^r}
    \lesssim (r - 1)\norm{f}_{L^r}
    \leq r\norm{f}_{L^r}, \qquad r
    \geq 4,
\]";
        let settings = TexSettings::default();
        for newline in ["\n", "\r\n"] {
            let source = source.replace('\n', newline);
            let output = formatted(&source, &source, &settings);
            assert!(
                output.contains(&expected.replace('\n', newline)),
                "{output}"
            );
            assert!(
                output.contains(&format!("{newline}        & = \\frac12")),
                "{output}"
            );
            assert!(!output.contains("                    &"));
            assert_eq!(formatted(&output, &source, &settings), output);
            assert_eq!(formatted(&output, &output, &settings), output);
            assert!(
                source
                    .split_ascii_whitespace()
                    .eq(output.split_ascii_whitespace())
            );
        }
    }

    #[test]
    fn operators_respect_threshold_math_delimiters_and_groups() {
        let settings = TexSettings::default();
        for n in [14, 15] {
            let x = "x".repeat(n);
            let source = format!("\\[\n  {x} = y\n                     + z\n\\]");
            let formatted_text = formatted(&source, &source, &settings);
            if n == 14 {
                assert!(
                    formatted_text.contains(&format!("{x} = y\n                 + z")),
                    "{formatted_text}"
                );
            } else {
                assert!(
                    formatted_text.contains(&format!("{x}\n    = y\n    + z")),
                    "{formatted_text}"
                );
            }
        }
        let literal = r"% \[ fake = equation
\[
  \text{a = b
                + c} + (b
                - c)
\]
\[
  \longcommand = x % protected
                   \leq 2
\]
\[
  x = y
      \leqExtra u
\]
$abcdefghijklmno = y
                      + z$";
        assert_eq!(formatted(literal, literal, &settings), literal);
    }

    #[test]
    fn long_first_column_uses_hanging_indent_and_unpadded_row_endings() {
        let original = r"\begin{align}
  \label{eq:energy}
  \partial_t Energy & \leq
      A \notag                  \\
               & \quad + B
        + C \notag \\
               & \quad + D
\end{align}";
        let expected = r"\begin{align}
  \label{eq:energy}
  \partial_t Energy
    & \leq A \notag \\
    & \quad + B + C \notag \\
    & \quad + D
\end{align}";
        for source in [original, expected] {
            assert_eq!(
                formatted(source, original, &TexSettings::default()),
                expected
            );
        }
    }
    #[test]
    fn short_equations_keep_formatter_padding_and_breaks_are_independent() {
        let settings = TexSettings::default();
        let source = r"\begin{align*}
  a & = b \\
  abcdefghi & = c
\end{align*}";
        let padded = source.replace("a & = b ", "a         & = b          ");
        let result = formatted(source, &padded, &settings);
        assert_eq!(result, source.replace("a &", "a         &"));
        let mut settings = TexSettings {
            align_row_breaks: true,
            ..settings
        };
        assert_eq!(formatted(source, &padded, &settings), padded);
        settings.align_first_column_limit = 9;
        settings.badness_configuration["indentWidth"] = 3.into();
        assert!(formatted(source, &padded, &settings).contains("abcdefghi\n      & = c"));
        settings.align_first_column_limit = 10;
        let ten = source.replace("abcdefghi", "abcdefghij");
        assert!(formatted(&ten, &ten, &settings).contains("abcdefghij\n      & = c"));
    }

    #[test]
    fn alignment_counts_the_column_without_layout_parameters_and_preserves_tight_table_cells() {
        let source = r"\begin{alignedat}[t]{1}abcdefghi &=x\end{alignedat}
\begin{tabular}{c}
a\\
b         \\
\end{tabular}";
        let expected = source.replace("b         ", "b ");
        assert_eq!(formatted(source, source, &TexSettings::default()), expected);
    }

    #[test]
    fn alignment_ignores_literals_escapes_groups_and_text_outside_the_layout() {
        let source = r"% \begin{align}a longer name & x     \\ \end{align}
\verb|\begin{align}a longer name & x \\ \end{align}|
\begin{align}
  \text{abc \& def} &= 2     \\[2pt]
         & = x
\end{align}
ordinary text       \\";
        let expected = source
            .replace(
                r"\text{abc \& def} &= 2     ",
                "\\text{abc \\& def}\n    & = 2 ",
            )
            .replace("         & = x", "    & = x");
        for newline in ["\n", "\r\n"] {
            let source = source.replace('\n', newline);
            let expected = expected.replace('\n', newline);
            assert_eq!(
                formatted(&source, &source, &TexSettings::default()),
                expected
            );
            assert_eq!(
                formatted(&expected, &expected, &TexSettings::default()),
                expected
            );
        }
    }

    #[test]
    fn keeps_authored_breaks_and_ampersands_without_losing_indentation() {
        let old = "α\nβ γ\n\\begin{align}\nx &= 2 \\\\\nlong &= 3\n\\end{align}\n";
        let new = "α β\nγ\n\\begin{align}\n  x    & = 2 \\\\\n  long & = 3\n\\end{align}\n";
        assert_eq!(
            preserve(old, new, true, true).unwrap(),
            old.replace("\nx &= ", "\n  x    & = ")
                .replace("\nlong &= ", "\n  long & = ")
        );
        assert!(preserve(old, new, false, false).is_none());
        assert!(preserve(old, &format!("!{new}"), true, true).is_none());
        assert!(
            preserve(
                r"\&a \verb|a&b| % &x",
                r"\& a \verb|a & b| % & x",
                false,
                true
            )
            .is_none()
        );
        assert_eq!(
            preserve("a &b\r\nc", "a    & b c", true, false).unwrap(),
            "a    & b\r\nc"
        );
        assert_eq!(
            preserve("a &b\r\nc", "a    & b c", false, true).unwrap(),
            "a &b c"
        );
    }
}
