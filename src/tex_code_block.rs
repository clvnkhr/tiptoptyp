//! Explicit LaTeX example formatting. Untagged literal code stays untouched.
use crate::document::DocumentKind;
use std::ops::Range;
use typst_syntax::{LinkedNode, Side, Source, SyntaxKind};

pub(crate) struct Block {
    pub(crate) bytes: Range<usize>,
    fence: String,
}

fn language(tag: &str) -> bool {
    tag.eq_ignore_ascii_case("tex") || tag.eq_ignore_ascii_case("latex")
}

fn listing_language(options: &str) -> Option<&str> {
    let mut braces = 0_usize;
    let mut start = 0;
    let mut selected = None;
    let mut escaped = false;
    for (at, ch) in options.char_indices().chain([(options.len(), ',')]) {
        if std::mem::take(&mut escaped) {
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '{' => braces += 1,
            '}' => braces = braces.checked_sub(1)?,
            ',' if braces == 0 => {
                if let Some((key, value)) = options[start..at].split_once('=')
                    && key.trim() == "language"
                {
                    if selected.is_some() {
                        return None;
                    }
                    let value = value.trim();
                    selected = Some(
                        value
                            .strip_prefix('{')
                            .and_then(|s| s.strip_suffix('}'))
                            .unwrap_or(value),
                    );
                }
                start = at + 1;
            }
            _ => {}
        }
    }
    (braces == 0).then_some(selected).flatten()
}

fn tex_header(header: &str, options: &str) -> bool {
    let options = options.trim();
    if header == r"\begin{minted}" {
        let Some((prefix, tag)) = options.rsplit_once('{') else {
            return false;
        };
        let prefix = prefix.trim();
        (prefix.is_empty() || prefix.starts_with('[') && prefix.ends_with(']'))
            && tag.strip_suffix('}').is_some_and(language)
    } else if header == r"\begin{lstlisting}" {
        options
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .and_then(listing_language)
            .is_some_and(language)
    } else {
        false
    }
}

pub(crate) fn at(source: &str, caret: usize, kind: DocumentKind) -> Option<Block> {
    let (start, close, fence) = match kind {
        DocumentKind::Tex => {
            let [header, close] = crate::delimiters::tex_literal_block_at(source, caret)?;
            let header_tail = source[header.end..close.start].split_once('\n')?.0;
            if !tex_header(&source[header.clone()], header_tail) {
                return None;
            }
            (header.end, close.start, source[close].to_owned())
        }
        DocumentKind::Typst => {
            let parsed = Source::detached(source);
            let root = LinkedNode::new(parsed.root());
            let mut node = root.leaf_at(caret, Side::After)?;
            while node.kind() != SyntaxKind::Raw {
                node = node.parent()?.clone();
            }
            let tag = node
                .children()
                .find(|node| node.kind() == SyntaxKind::RawLang)?;
            let open = node
                .children()
                .next()
                .filter(|node| node.kind() == SyntaxKind::RawDelim)?;
            let close = node
                .children()
                .next_back()
                .filter(|node| node.kind() == SyntaxKind::RawDelim)?;
            if open.range().len() < 3
                || close.range().start <= tag.range().end
                || !language(tag.leaf_text())
            {
                return None;
            }
            let start = tag.range().end;
            if !source[start..close.range().start]
                .split_once('\n')?
                .0
                .trim()
                .is_empty()
            {
                return None;
            }
            (start, close.range().start, close.leaf_text().to_string())
        }
        _ => return None,
    };
    let start = start + source[start..close].find('\n')? + 1;
    let end = start + source[start..close].rfind('\n').map_or(0, |at| at + 1);
    if !source[end..close].trim().is_empty() || !(start..=end).contains(&caret) {
        return None;
    }
    Some(Block {
        bytes: start..end,
        fence,
    })
}

impl Block {
    pub(crate) fn format(
        &self,
        source: &str,
        root: &std::path::Path,
        tool: &crate::toolchain::ToolResolution,
    ) -> Result<String, String> {
        let payload = &source[self.bytes.clone()];
        if payload.trim().is_empty() {
            return Ok(source.to_owned());
        }
        let indent = payload
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.len() - line.trim_start_matches([' ', '\t']).len())
            .min()
            .unwrap_or(0);
        let prefix = &payload
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap()[..indent];
        let mut input = String::with_capacity(payload.len());
        for line in payload.lines() {
            input.push_str(line.strip_prefix(prefix).unwrap_or(line));
            input.push('\n');
        }
        let result = crate::tex::format_example(&input, root, tool)?;
        if result.trim().is_empty() || result.contains(&self.fence) {
            return Err("The formatter returned invalid code-block boundaries.".into());
        }
        let newline = if payload.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut replacement = String::new();
        for line in result.lines() {
            if !line.is_empty() {
                replacement.push_str(prefix);
                replacement.push_str(line);
            }
            replacement.push_str(newline);
        }
        let mut output = source.to_owned();
        output.replace_range(self.bytes.clone(), &replacement);
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_tex_examples_have_format_targets() {
        let body = "\\begin{align}\nx &= 2\n\\end{align}\n";
        for (head, tail, kind, supported) in [
            (
                "\x60\x60\x60tex\n",
                "\x60\x60\x60",
                DocumentKind::Typst,
                true,
            ),
            (
                "\x60\x60\x60python\n",
                "\x60\x60\x60",
                DocumentKind::Typst,
                false,
            ),
            (
                "\\begin{minted}[breaklines]{LaTeX}\n",
                "\\end{minted}",
                DocumentKind::Tex,
                true,
            ),
            (
                "\\begin{lstlisting}[caption={An example, language=Python},language=TeX]\n",
                "\\end{lstlisting}",
                DocumentKind::Tex,
                true,
            ),
            (
                "\\begin{lstlisting}[caption={An example, language=TeX, false hit}]\n",
                "\\end{lstlisting}",
                DocumentKind::Tex,
                false,
            ),
            (
                "\\begin{verbatim}\n",
                "\\end{verbatim}",
                DocumentKind::Tex,
                false,
            ),
        ] {
            let source = format!("{head}{body}{tail}");
            let found = at(&source, head.len() + 3, kind);
            assert_eq!(found.is_some(), supported, "{source}");
            if let Some(block) = found {
                assert_eq!(&source[block.bytes], body);
            }
        }
    }
}
