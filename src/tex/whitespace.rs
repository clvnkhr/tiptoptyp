//! Project a formatter's whitespace changes onto the user's line/column policy.
//! Never synthesize a token. For a structural edit the formatter owns the result.
use super::settings::TexSettings;
use std::borrow::Cow;
use tiptoptyp_core::text::{LspTextEdit, ScalarOffset, apply_text_edits};

pub(crate) fn apply<'a>(
    source: &str,
    edits: &'a [LspTextEdit],
    settings: &TexSettings,
) -> Result<Cow<'a, [LspTextEdit]>, String> {
    if edits.is_empty()
        || (!settings.preserve_line_breaks && (settings.align_ampersands || !source.contains('&')))
    {
        return Ok(Cow::Borrowed(edits));
    }
    let output = apply_text_edits(source, edits, [ScalarOffset::new(0); 2])?.text;
    let Some(adapted) = preserve(
        source,
        &output,
        settings.preserve_line_breaks,
        !settings.align_ampersands,
    ) else {
        return Ok(Cow::Borrowed(edits));
    };
    Ok(Cow::Owned(super::minimal_edits(source, &adapted)))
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
    let mut ignore = if amp && source.contains('&') {
        crate::delimiters::tex_ignored_ranges(source)
            .into_iter()
            .peekable()
    } else {
        Vec::new().into_iter().peekable()
    };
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
        let is_amp = amp && ch == '&' && {
            while ignore.peek().is_some_and(|r| r.end <= i) {
                ignore.next();
            }
            !ignore.peek().is_some_and(|r| r.contains(&i))
                && source[..i]
                    .bytes()
                    .rev()
                    .take_while(|b| *b == b'\\')
                    .count()
                    .is_multiple_of(2)
        };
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_authored_breaks_and_ampersands_without_losing_indentation() {
        let old = "α\nβ γ\n\\begin{align}\nx &= 2 \\\\\nlong &= 3\n\\end{align}\n";
        let new = "α β\nγ\n\\begin{align}\n  x    & = 2 \\\\\n  long & = 3\n\\end{align}\n";
        assert_eq!(
            preserve(old, new, true, true).unwrap(),
            old.replace("\nx ", "\n  x ")
                .replace("\nlong ", "\n  long ")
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
