//! Typst template and safe source generation for the Markdown adapter.
use std::fmt::Write as _;

pub(crate) const DEFAULT_PREAMBLE: &str = include_str!("markdown.typ");

pub(super) fn typst_source(preamble: &str, markdown: &str) -> String {
    let mut source = String::with_capacity(preamble.len() + markdown.len() + 24);
    source.push_str(preamble);
    source.push_str("\n#render-markdown(\"");
    // Keep document bytes in one string argument, including delimiters,
    // trailing backslashes and Unicode line separators.
    for character in markdown.chars() {
        match character {
            '\\' => source.push_str("\\\\"),
            '"' => source.push_str("\\\""),
            '\n' => source.push_str("\\n"),
            '\r' => source.push_str("\\r"),
            '\t' => source.push_str("\\t"),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                write!(&mut source, "\\u{{{:x}}}", u32::from(c))
                    .expect("writing to a string cannot fail");
            }
            c => source.push(c),
        }
    }
    source.push_str("\")\n");
    source
}

#[cfg(test)]
mod tests {
    use super::*;
    use typst_syntax::{SyntaxKind, ast};

    #[test]
    fn emitted_typst_receives_the_exact_markdown_as_one_string() {
        let markdown =
            "# Hi \"there\"\r\n\\u{61}\t🦀\u{0}\u{2028}\u{2029}\n\") #panic(\"wrong\")\\";
        let preamble = "#let render-markdown(body) = body // trailing comment";
        let compiled_source = typst_source(preamble, markdown);
        assert!(compiled_source.starts_with(preamble));
        let syntax = typst_syntax::parse(&compiled_source);
        assert!(!syntax.diagnosis().errors);
        let calls = syntax
            .children()
            .filter(|child| child.kind() == SyntaxKind::FuncCall)
            .collect::<Vec<_>>();
        assert_eq!(calls.len(), 1);
        let call = calls[0].cast::<ast::FuncCall>().unwrap();
        let arguments = call.args().items().collect::<Vec<_>>();
        let [ast::Arg::Pos(ast::Expr::Str(argument))] = arguments.as_slice() else {
            panic!("expected exactly one string argument");
        };
        assert_eq!(argument.get().as_str(), markdown);
    }
}
