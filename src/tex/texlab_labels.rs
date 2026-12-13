//! Give TexLab one token for a label key it would otherwise split at TeX
//! punctuation. The editor, build tools and files retain the original source.
use crate::{
    editor_features::tex_targets::texlab_label_arguments,
    lsp::protocol::{CompletionItem, LspDiagnostic},
};
use regex::Regex;
use serde_json::Value;
use std::sync::{Arc, LazyLock};
use tiptoptyp_core::text::{LspPosition, LspRange};

// TexLab treats private-use code points as ordinary key characters. Each
// substitution occupies one UTF-16 code unit, just like the original ASCII.
const TOKEN_BREAKS: [char; 5] = ['\\', '$', '{', '}', ','];
// After masking a control symbol's backslash, its punctuation must not
// turn into a comment or close an optional label argument.
const PUNCTUATION: [char; 9] = ['\\', '$', '{', '}', ',', '%', '#', '[', ']'];
const ESCAPE_START: u32 = 0xE7F0;
static LABEL_ARGUMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\\(?:label|[a-zA-Z]*ref[a-zA-Z]*)\*?\s*(?:%[^\r\n]*\s+)*(?:\[[^\]\r\n]*\]\s*)?[{\[][^\r\n}]*(?:\}\s*\{[^\r\n}]*)?[\\$\{,]",
    )
    .unwrap()
});

#[derive(Debug)]
pub(super) struct Projection {
    pub(super) source: Arc<str>,
    // Only a self-contained source lets the server see every protected key.
    // Included files it reads from disk have their original spelling.
    possibly_external: Vec<LspRange>,
}

impl Projection {
    pub(super) fn new(source: &str) -> Option<Self> {
        if !LABEL_ARGUMENT.is_match(source) || source.chars().any(|ch| escaped_index(ch).is_some())
        {
            return None;
        }
        let (arguments, standalone) = texlab_label_arguments(source);
        let mut projected = None;
        let mut previous = 0;
        let mut position = LspPosition::new(0, 0);
        let mut possibly_external = Vec::new();
        for range in arguments {
            let key = &source[range.clone()];
            if !projectable(key) {
                continue;
            }
            let text = projected.get_or_insert_with(|| String::with_capacity(source.len()));
            let before = &source[previous..range.start];
            text.push_str(before);
            text.extend(key.chars().map(escape));
            if !standalone {
                position = advance(position, before);
                let start = position;
                position = advance(start, key);
                possibly_external.push(LspRange {
                    start,
                    end: position,
                });
            }
            previous = range.end;
        }
        let mut projected = projected?;
        projected.push_str(&source[previous..]);
        Some(Self {
            source: Arc::from(projected),
            possibly_external,
        })
    }

    pub(super) fn diagnostics(&self, diagnostics: &mut Vec<LspDiagnostic>) {
        diagnostics.retain_mut(|diagnostic| {
            if matches!(
                diagnostic.message.as_str(),
                "Undefined reference" | "Unused label"
            ) && matches!(
                diagnostic.code.as_ref().and_then(Value::as_u64),
                Some(9 | 10)
            ) && self.possibly_external(&diagnostic.range)
            {
                return false;
            }
            restore(&mut diagnostic.message, false);
            restore_json(&mut diagnostic.raw);
            true
        });
    }

    fn possibly_external(&self, range: &LspRange) -> bool {
        let start = position_key(range.start);
        let at = self
            .possibly_external
            .partition_point(|key| position_key(key.end) <= start);
        self.possibly_external.get(at).is_some_and(|key| {
            position_key(key.start) <= start && position_key(range.end) <= position_key(key.end)
        })
    }

    pub(super) fn completion(&self, item: &mut CompletionItem) {
        restore(&mut item.label, false);
        for value in [
            &mut item.detail,
            &mut item.documentation,
            &mut item.filter_text,
            &mut item.sort_text,
        ]
        .into_iter()
        .flatten()
        {
            restore(value, false);
        }
        let snippet = item.insert_text_is_snippet;
        restore(&mut item.insert_text, snippet);
        if let Some(edit) = &mut item.text_edit {
            restore(&mut edit.new_text, snippet);
        }
        for edit in &mut item.additional_text_edits {
            restore(&mut edit.new_text, false);
        }
    }

    pub(super) fn hover(&self, contents: &mut Option<String>) {
        if let Some(contents) = contents {
            restore(contents, false);
        }
    }
}

fn projectable(key: &str) -> bool {
    if key.contains(['\r', '\n', '\0']) || !key.contains(TOKEN_BREAKS) {
        return false;
    }
    let mut chars = key.chars();
    while let Some(ch) = chars.next() {
        if ch == '%' {
            return false;
        }
        if ch == '\\' {
            chars.next();
        }
    }
    true
}

fn position_key(position: LspPosition) -> (u32, u32) {
    (position.line.get(), position.character.get())
}

fn advance(position: LspPosition, text: &str) -> LspPosition {
    let (mut line, mut column) = position_key(position);
    for ch in text.chars() {
        if ch == '\n' {
            line += 1;
            column = 0;
        } else {
            column += ch.len_utf16() as u32;
        }
    }
    LspPosition::new(line, column)
}

fn escaped_index(ch: char) -> Option<usize> {
    (ch as u32)
        .checked_sub(ESCAPE_START)
        .map(|index| index as usize)
        .filter(|&index| index < PUNCTUATION.len())
}

fn escape(ch: char) -> char {
    match PUNCTUATION.iter().position(|&original| original == ch) {
        Some(index) => char::from_u32(ESCAPE_START + index as u32).unwrap(),
        None => ch,
    }
}

fn restore(text: &mut String, snippet: bool) {
    if text.chars().any(|ch| escaped_index(ch).is_some()) {
        let mut restored = String::with_capacity(text.len());
        for ch in text.chars() {
            if let Some(index) = escaped_index(ch) {
                let ch = PUNCTUATION[index];
                if snippet && matches!(ch, '\\' | '$' | '}') {
                    restored.push('\\');
                }
                restored.push(ch);
            } else {
                restored.push(ch);
            }
        }
        *text = restored;
    }
}

fn restore_json(value: &mut Value) {
    match value {
        Value::String(text) => restore(text, false),
        Value::Array(values) => values.iter_mut().for_each(restore_json),
        Value::Object(values) => values.values_mut().for_each(restore_json),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(key: &str) -> String {
        key.chars().map(escape).collect()
    }

    #[test]
    fn round_trip_preserves_utf16_positions_and_non_reference_text() {
        let key = r"eq:α😀\detokenize{f_{2},x}$\%";
        let source = format!(
            "\\documentclass{{article}}\r\n😀 \\label{{{key}}} \\eqref{{{key}}}\r\n\
             $a+b$ \\cite{{bibliography,key}} \\label{{plain-foo_bar[1]}}\r\n\
             % \\label{{comment$}}\r\n\\verb|\\ref{{literal$}}|\r\n\
             \\detokenize{{\\ref{{quoted$}}}} \\string\\label{{string$}} \\\\label{{escaped$}}",
        );
        let projection = Projection::new(&source).unwrap();
        assert_eq!(&*projection.source, source.replace(key, &encode(key)));
        assert_eq!(
            projection.source.encode_utf16().count(),
            source.encode_utf16().count()
        );
        let mut restored = projection.source.to_string();
        restore(&mut restored, false);
        assert_eq!(restored, source);
        assert!(Projection::new(&format!("{source} {}", escape('$'))).is_none());
    }

    #[test]
    fn single_key_commas_and_balanced_groups_are_distinct_from_list_separators() {
        let source = r"\label[theorem]{name,part} \ref{name,part} \cref{a$,b{c,d},ordinary}";
        let expected = format!(
            r"\label[theorem]{{{0}}} \ref{{{0}}} \cref{{{1},{2},ordinary}}",
            encode("name,part"),
            encode("a$"),
            encode("b{c,d}"),
        );
        assert_eq!(&*Projection::new(source).unwrap().source, expected);
        let source = r"\crefrange{ordinary}{second$}";
        assert_eq!(
            &*Projection::new(source).unwrap().source,
            format!(r"\crefrange{{ordinary}}{{{}}}", encode("second$"))
        );
        assert!(Projection::new(r"\label{broken$").is_none());
    }

    fn diagnostic(range: LspRange, code: u64, message: &str) -> LspDiagnostic {
        crate::lsp::protocol::parse_diagnostic(&serde_json::json!({
            "range": range, "code": code, "source": "texlab", "message": message,
            "relatedInformation": [{"message": encode(r"See eq:n{α}$")}]
        }))
        .unwrap()
    }

    #[test]
    fn cross_file_admission_only_filters_unresolved_protected_keys() {
        let source = "\\documentclass{article}\r\n\\input{chapter}\r\n😀 \\ref{eq:n{α}$}";
        let projection = Projection::new(source).unwrap();
        let [key] = projection.possibly_external.as_slice() else {
            panic!("expected a single protected key");
        };
        assert_eq!(key.start, LspPosition::new(2, 8));
        assert_eq!(key.end, LspPosition::new(2, 16));
        let before = LspRange {
            start: LspPosition::new(2, 0),
            end: LspPosition::new(2, 2),
        };
        let mut findings = vec![
            diagnostic(*key, 10, "Undefined reference"),
            diagnostic(before, 10, "Undefined reference"),
            diagnostic(*key, 14, &format!("Duplicate label {}", escape('$'))),
        ];
        projection.diagnostics(&mut findings);
        assert_eq!(findings.len(), 2);
        assert_eq!(findings[0].range, before);
        assert_eq!(findings[1].range, *key);
        assert_eq!(findings[1].message, "Duplicate label $");
        assert_eq!(findings[1].raw["message"], "Duplicate label $");
        assert_eq!(
            findings[1].raw["relatedInformation"][0]["message"],
            "See eq:n{α}$"
        );

        let projection = Projection::new(r"\documentclass{article} \ref{eq:n{α}$}").unwrap();
        let mut findings = vec![diagnostic(*key, 10, "Undefined reference")];
        projection.diagnostics(&mut findings);
        assert_eq!(findings.len(), 1);
    }

    #[test]
    fn protected_completion_returns_literal_tex_even_in_a_snippet_placeholder() {
        let projection = Projection::new(r"\label{eq:\detokenize{x}$}").unwrap();
        let key = r"eq:\detokenize{x}$";
        let value = serde_json::json!([{
            "label": encode(key),
            "insertTextFormat": 2,
            "insertText": format!("{}{{1:{}}}{}0", '$', encode(key), '$'),
        }]);
        let (_, mut items) = crate::lsp::protocol::parse_completion_result(&value).unwrap();
        assert_eq!(items.len(), 1);
        let item = &mut items[0];
        projection.completion(item);
        assert_eq!(item.label, key);
        let expanded = crate::completion_edit::expand_lsp_snippet(&item.insert_text).unwrap();
        assert_eq!(expanded.text, key);
    }
}
