use super::{MAX_BIB_BYTES, MAX_ENTRY_BYTES, identifier};
use std::{collections::BTreeMap, ops::Range, sync::Arc};

mod canonical_key;
mod summary;

pub(crate) use canonical_key::{DEFAULT_KEY_PATTERN, KeyPattern};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) key: String,
    pub(crate) bibtex: String,
    pub(super) fields: BTreeMap<String, Option<String>>,
    key_range: Range<usize>,
}

impl Entry {
    pub(crate) fn doi(&self) -> Option<String> {
        let value = self.fields.get("doi")?.as_ref()?;
        match identifier::Identifier::parse(&identifier_literal(value)).ok()? {
            identifier::Identifier::Doi(value) => Some(value),
            _ => None,
        }
    }

    pub(super) fn arxiv(&self) -> Option<String> {
        for field in ["eprint", "arxiv", "url"] {
            if let Some(Some(value)) = self.fields.get(field)
                && let Some(id) = identifier::arxiv_identity(&identifier_literal(value))
            {
                return Some(id);
            }
        }
        self.doi().and_then(|doi| {
            doi.strip_prefix("10.48550/arxiv.")
                .and_then(identifier::arxiv_identity)
        })
    }
}

fn identifier_literal(value: &str) -> String {
    let mut value = value.trim();
    while let Some(inner) = value
        .strip_prefix('{')
        .and_then(|value| value.strip_suffix('}'))
    {
        let mut depth = 0_isize;
        if inner.chars().any(|character| {
            if character == '{' {
                depth += 1;
            }
            if character == '}' {
                depth -= 1;
            }
            depth < 0
        }) || depth != 0
        {
            break;
        }
        value = inner.trim();
    }
    let mut output = String::with_capacity(value.len());
    let mut characters = value.chars().peekable();
    while let Some(character) = characters.next() {
        if character == '\\'
            && characters
                .peek()
                .is_some_and(|character| matches!(character, '_' | '%' | '&' | '#' | '{' | '}'))
        {
            output.push(characters.next().unwrap());
        } else {
            output.push(character);
        }
    }
    output
}

pub(crate) fn validate_key(key: &str) -> Result<(), String> {
    if key.is_empty()
        || key.len() > 128
        || !key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b':' | b'.' | b'+'))
    {
        return Err("Use a citation key of 1–128 letters, numbers, _, -, :, ., or +.".into());
    }
    Ok(())
}

pub(crate) struct KeySpan {
    pub(crate) bytes: Range<usize>,
    pub(crate) entry: Range<usize>,
    pub(crate) declaration: bool,
}

/// Parse the original bibliography instead of searching field text for a
/// spelling. The returned offsets always address the supplied source.
pub(crate) fn key_spans(source: &str) -> Result<Vec<KeySpan>, String> {
    let mut spans = Vec::new();
    for (entry, layout) in layout(source).map_err(|(message, _)| message)? {
        spans.push(KeySpan {
            bytes: layout.bytes.start + entry.key_range.start
                ..layout.bytes.start + entry.key_range.end,
            entry: layout.bytes.clone(),
            declaration: true,
        });
        for field in layout.fields {
            let name = &source[field.name];
            let aliases = name.eq_ignore_ascii_case("ids");
            if !aliases
                && !["crossref", "xref", "related", "xdata", "entryset"]
                    .iter()
                    .any(|known| name.eq_ignore_ascii_case(known))
            {
                continue;
            }
            let raw = &source[field.value.clone()];
            let inner = raw
                .strip_prefix('{')
                .and_then(|value| value.strip_suffix('}'))
                .or_else(|| {
                    raw.strip_prefix('"')
                        .and_then(|value| value.strip_suffix('"'))
                });
            let Some(inner) = inner else { continue };
            let mut at = field.value.start + 1;
            for part in inner.split(',') {
                let key = part.trim();
                let start = at + part.len() - part.trim_start().len();
                at += part.len() + 1;
                if crate::tex::labels::literal_key(key) {
                    spans.push(KeySpan {
                        bytes: start..start + key.len(),
                        entry: layout.bytes.clone(),
                        declaration: aliases,
                    });
                }
            }
        }
    }
    Ok(spans)
}

pub(crate) fn parse_entry(source: &str) -> Result<Entry, String> {
    if source.len() > MAX_ENTRY_BYTES {
        return Err("The citation entry is too large.".into());
    }
    let mut entries = parse(source, true)?;
    if entries.len() != 1 {
        return Err("Review exactly one BibTeX entry.".into());
    }
    let entry = entries.remove(0);
    validate_key(&entry.key)?;
    Ok(entry)
}

pub(super) fn parse_export_entry(source: &str) -> Result<Entry, String> {
    let error = match parse_entry(source) {
        Ok(entry) => return Ok(entry),
        Err(error) => error,
    };
    if source.len() > MAX_ENTRY_BYTES {
        return Err(error);
    }
    // Some exports use a bare full month name, which BibTeX treats as an
    // undefined macro. Turn that field into a literal and revalidate the entry.
    let Ok(entries) = layout(source) else {
        return Err(error);
    };
    let [(_, layout)] = entries.as_slice() else {
        return Err(error);
    };
    let Some(month) = layout
        .fields
        .iter()
        .find(|field| source[field.name.clone()].eq_ignore_ascii_case("month"))
    else {
        return Err(error);
    };
    let value = &source[month.value.clone()];
    let normalized = value.to_ascii_lowercase();
    if !matches!(
        normalized.as_str(),
        "january"
            | "february"
            | "march"
            | "april"
            | "may"
            | "june"
            | "july"
            | "august"
            | "september"
            | "october"
            | "november"
            | "december"
    ) {
        return Err(error);
    }
    let mut literal = source.to_owned();
    literal.replace_range(month.value.clone(), &format!("{{{value}}}"));
    parse_entry(&literal)
}

pub(crate) fn rekey(source: &str, key: &str) -> Result<String, String> {
    validate_key(key)?;
    let entry = parse_entry(source)?;
    let mut output = entry.bibtex.clone();
    output.replace_range(entry.key_range, key);
    Ok(output)
}

pub(super) fn parse_database(source: &str) -> Result<Vec<Entry>, String> {
    parse(source, false)
}

pub(crate) fn citation_summaries(
    source: &str,
) -> Result<impl Iterator<Item = (String, usize, Option<Arc<str>>)>, String> {
    let mut previous = 0;
    let mut line = 1;
    let entries = layout(source).map_err(|(message, _)| message)?;
    Ok(entries.into_iter().map(move |(entry, layout)| {
        // Advance once through the database, including comments and multiline entries.
        let start = layout.bytes.start;
        line += source[previous..start]
            .bytes()
            .filter(|b| *b == b'\n')
            .count();
        previous = start;
        let summary = summary::of(&entry);
        (entry.key, line, summary)
    }))
}

fn parse(source: &str, standalone: bool) -> Result<Vec<Entry>, String> {
    parse_traced(source, standalone, None).map_err(|(message, _)| message)
}

fn parse_traced(
    source: &str,
    standalone: bool,
    layout: Option<&mut Vec<EntryLayout>>,
) -> Result<Vec<Entry>, (String, usize)> {
    if source.len() > MAX_BIB_BYTES {
        return Err(("The bibliography exceeds the 16 MiB limit.".into(), 0));
    }
    if let Some(at) = source.find('\0') {
        return Err(("The bibliography contains a null character.".into(), at));
    }
    let mut parser = Parser {
        source,
        cursor: usize::from(source.starts_with('\u{feff}')) * 3,
        macros: BTreeMap::new(),
        expanded_bytes_remaining: 2 * MAX_BIB_BYTES,
        standalone,
    };
    parse_entries(&mut parser, layout).map_err(|message| (message, parser.cursor))
}

fn parse_entries(
    parser: &mut Parser<'_>,
    mut layout: Option<&mut Vec<EntryLayout>>,
) -> Result<Vec<Entry>, String> {
    let source = parser.source;
    let standalone = parser.standalone;
    let mut entries = Vec::new();
    while parser.skip() {
        let start = parser.cursor;
        if layout.is_some() && parser.peek() != Some(b'@') {
            parser.cursor = source[start..]
                .find(['@', '\n'])
                .map_or(source.len(), |end| {
                    start + end + usize::from(source.as_bytes()[start + end] == b'\n')
                });
            continue;
        }
        parser.require(b'@')?;
        let kind = parser.name()?.to_ascii_lowercase();
        let kind_end = parser.cursor;
        parser.skip();
        let closing = match parser.next() {
            Some(b'{') => b'}',
            Some(b'(') => b')',
            _ => return parser.error(),
        };
        if kind == "comment" {
            parser.comment(closing)?;
            continue;
        }
        if kind == "preamble" {
            if standalone {
                return Err("Review one standalone entry, without a BibTeX preamble.".into());
            }
            parser.value()?;
            parser.skip();
            parser.eat(b',');
            parser.skip();
            parser.require(closing)?;
            continue;
        }
        parser.skip();
        if kind == "string" {
            if standalone {
                return Err(
                    "Review one standalone entry, without external BibTeX string definitions."
                        .into(),
                );
            }
            let name = parser.name()?.to_ascii_lowercase();
            parser.skip();
            parser.require(b'=')?;
            parser.skip();
            let (value, _) = parser.value()?;
            parser.skip();
            parser.eat(b',');
            parser.skip();
            parser.require(closing)?;
            parser.macros.insert(name, value);
            continue;
        }
        let key_start = parser.cursor;
        while parser.peek().is_some_and(|c| c != b',' && c != closing) {
            parser.cursor += 1;
        }
        let key_end = parser.cursor;
        let key_text = source[key_start..key_end].trim();
        if key_text.is_empty()
            || key_text.chars().any(|c| {
                c.is_whitespace()
                    || matches!(c, '{' | '}' | '(' | ')' | '"' | '%' | '@' | '=' | '#')
            })
        {
            return Err("A bibliography entry has an invalid citation key.".into());
        }
        let key_offset = source[key_start..key_end].find(key_text).unwrap();
        let mut fields = BTreeMap::new();
        let mut ordered_fields = Vec::new();
        if !parser.eat(closing) {
            parser.require(b',')?;
            loop {
                parser.skip();
                if parser.eat(closing) {
                    break;
                }
                let name = parser.cursor;
                let field = parser.name()?.to_ascii_lowercase();
                let name = name..parser.cursor;
                parser.skip();
                parser.require(b'=')?;
                parser.skip();
                let value_start = parser.cursor;
                let (value, value_end) = parser.value()?;
                if layout.is_some() {
                    ordered_fields.push(FieldLayout {
                        name,
                        value: value_start..value_end,
                    });
                }
                if fields.insert(field, value).is_some() {
                    return Err("A BibTeX entry repeats a field name.".into());
                }
                parser.skip();
                if parser.eat(closing) {
                    break;
                }
                parser.require(b',')?;
            }
        }
        if parser.cursor - start > MAX_ENTRY_BYTES {
            return Err("A bibliography entry is too large.".into());
        }
        if let Some(layout) = &mut layout {
            layout.push(EntryLayout {
                bytes: start..parser.cursor,
                kind_end,
                closing,
                fields: ordered_fields,
            });
        }
        entries.push(Entry {
            key: key_text.to_owned(),
            bibtex: source[start..parser.cursor].to_owned(),
            fields,
            key_range: (key_start + key_offset - start)
                ..(key_start + key_offset + key_text.len() - start),
        });
    }
    Ok(entries)
}

struct Parser<'a> {
    source: &'a str,
    cursor: usize,
    macros: BTreeMap<String, Option<String>>,
    expanded_bytes_remaining: usize,
    standalone: bool,
}
impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.source.as_bytes().get(self.cursor).copied()
    }
    fn next(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.cursor += 1;
        Some(byte)
    }
    fn eat(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.cursor += 1;
            true
        } else {
            false
        }
    }
    fn require(&mut self, byte: u8) -> Result<(), String> {
        if self.eat(byte) { Ok(()) } else { self.error() }
    }
    fn error<T>(&self) -> Result<T, String> {
        Err("The bibliography contains invalid or incomplete BibTeX. No file was changed.".into())
    }
    fn skip(&mut self) -> bool {
        loop {
            while self.peek().is_some_and(|c| c.is_ascii_whitespace()) {
                self.cursor += 1;
            }
            if self.eat(b'%') {
                while self.peek().is_some_and(|c| c != b'\n') {
                    self.cursor += 1;
                }
            } else {
                return self.peek().is_some();
            }
        }
    }
    fn name(&mut self) -> Result<&str, String> {
        let start = self.cursor;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b':' | b'.'))
        {
            self.cursor += 1;
        }
        if self.cursor == start {
            self.error()
        } else {
            Ok(&self.source[start..self.cursor])
        }
    }
    fn comment(&mut self, closing: u8) -> Result<(), String> {
        let opening = if closing == b'}' { b'{' } else { b'(' };
        let mut depth = 1;
        while let Some(byte) = self.next() {
            if byte == b'\\' {
                self.next();
                continue;
            }
            if byte == opening {
                depth += 1;
                if depth > 64 {
                    return self.error();
                }
            }
            if byte == closing {
                depth -= 1;
                if depth == 0 {
                    return Ok(());
                }
            }
        }
        self.error()
    }
    fn atom(&mut self) -> Result<Option<String>, String> {
        let quote = self.peek() == Some(b'"');
        if quote || self.peek() == Some(b'{') {
            self.cursor += 1;
            let start = self.cursor;
            let mut depth = usize::from(!quote);
            while let Some(byte) = self.next() {
                if byte == b'\\' {
                    self.next();
                    continue;
                }
                if byte == b'{' {
                    depth += 1;
                    if depth > 64 {
                        return self.error();
                    }
                } else if byte == b'}' {
                    if depth == 0 {
                        return self.error();
                    }
                    depth -= 1;
                    if !quote && depth == 0 {
                        return Ok(Some(self.source[start..self.cursor - 1].to_owned()));
                    }
                } else if byte == b'"' && quote && depth == 0 {
                    return Ok(Some(self.source[start..self.cursor - 1].to_owned()));
                }
            }
            return self.error();
        }
        let name = self.name()?.to_owned();
        if name.bytes().all(|c| c.is_ascii_digit()) {
            return Ok(Some(name));
        }
        let normalized = name.to_ascii_lowercase();
        if let Some(value) = self.macros.get(&normalized) {
            let length = value.as_ref().map_or(0, String::len);
            self.expanded_bytes_remaining = self
                .expanded_bytes_remaining
                .checked_sub(length)
                .ok_or_else(|| {
                    "Bibliography strings exceed the expansion size limit.".to_owned()
                })?;
            return Ok(value.clone());
        }
        if [
            "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
        ]
        .contains(&normalized.as_str())
        {
            return Ok(Some(normalized));
        }
        if self.standalone {
            return Err("Use literal field values in the reviewed entry, rather than an undefined BibTeX string.".into());
        }
        Ok(None)
    }
    fn value(&mut self) -> Result<(Option<String>, usize), String> {
        let mut value = self.atom()?;
        loop {
            let end = self.cursor;
            self.skip();
            if !self.eat(b'#') {
                return Ok((value, end));
            }
            self.skip();
            value = match value.zip(self.atom()?) {
                Some((left, right)) if left.len() + right.len() > MAX_ENTRY_BYTES => {
                    return Err("A bibliography field exceeds the entry size limit.".into());
                }
                Some((left, right)) => Some(left + &right),
                None => None,
            };
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct EditorSettings {
    pub(crate) lint: bool,
    pub(crate) format_on_manual_save: bool,
    pub(crate) sort_entries: bool,
    pub(crate) sort_fields: bool,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            lint: true,
            format_on_manual_save: true,
            sort_entries: false,
            sort_fields: false,
        }
    }
}

struct EntryLayout {
    bytes: Range<usize>,
    kind_end: usize,
    closing: u8,
    fields: Vec<FieldLayout>,
}

struct FieldLayout {
    name: Range<usize>,
    value: Range<usize>,
}

fn layout(source: &str) -> Result<Vec<(Entry, EntryLayout)>, (String, usize)> {
    let mut layout = Vec::new();
    let entries = parse_traced(source, false, Some(&mut layout))?;
    Ok(entries.into_iter().zip(layout).collect())
}

fn order_sensitive(entry: &Entry) -> bool {
    entry.bibtex.contains('%')
        || ["crossref", "xref", "xdata", "entryset"]
            .iter()
            .any(|field| entry.fields.contains_key(*field))
}

pub(crate) fn format_database(source: &str, settings: EditorSettings) -> Result<String, String> {
    use std::fmt::Write as _;
    let mut entries = layout(source).map_err(|(message, _)| message)?;
    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut formatted = Vec::with_capacity(entries.len());
    for (entry, layout) in &mut entries {
        if entry.bibtex.contains('%') {
            formatted.push(entry.bibtex.clone());
            continue;
        }
        let opening = if layout.closing == b'}' { '{' } else { '(' };
        let kind = &source[layout.bytes.start..layout.kind_end];
        let mut text = format!("{kind}{opening}{}", entry.key);
        if !layout.fields.is_empty() {
            write!(text, ",{newline}").unwrap();
        }
        if settings.sort_fields {
            layout
                .fields
                .sort_by_cached_key(|field| source[field.name.clone()].to_ascii_lowercase());
        }
        for field in &layout.fields {
            let name = &source[field.name.clone()];
            let value = &source[field.value.clone()];
            write!(text, "  {name} = {value},{newline}").unwrap();
        }
        text.push(char::from(layout.closing));
        formatted.push(text);
    }
    let mut order: Vec<_> = (0..entries.len()).collect();
    if settings.sort_entries {
        let sort =
            |run: &mut [usize]| run.sort_by(|&a, &b| entries[a].0.key.cmp(&entries[b].0.key));
        let mut start = 0;
        for at in 0..entries.len() {
            let (entry, location) = &entries[at];
            let low = at.checked_sub(1).map_or(0, |i| entries[i].1.bytes.end);
            let high = entries
                .get(at + 1)
                .map_or(source.len(), |(_, next)| next.bytes.start);
            if order_sensitive(entry)
                || !source[low..location.bytes.start]
                    .trim_matches('\u{feff}')
                    .trim()
                    .is_empty()
                || !source[location.bytes.end..high].trim().is_empty()
            {
                sort(&mut order[start..at]);
                start = at + 1;
            }
        }
        sort(&mut order[start..]);
    }
    let mut output = String::with_capacity(source.len());
    let mut at = 0;
    for ((_, location), index) in entries.iter().zip(order) {
        output.push_str(&source[at..location.bytes.start]);
        output.push_str(&formatted[index]);
        at = location.bytes.end;
    }
    output.push_str(&source[at..]);
    Ok(output)
}

pub(crate) fn lint_database(source: &str) -> Vec<crate::diagnostics::Diagnostic> {
    use crate::diagnostics::{
        Diagnostic, DiagnosticLocation, DiagnosticSeverity, DiagnosticSource,
    };
    let mut lines = vec![0];
    lines.extend(source.match_indices('\n').map(|(at, _)| at + 1));
    let diagnostic = |byte: usize, code: &str, message: String| {
        let at = lines.partition_point(|start| *start <= byte);
        Diagnostic {
            correction: None,
            provider: Some("BibTeX".into()),
            severity: DiagnosticSeverity::Error,
            source: DiagnosticSource::Main,
            location: Some(DiagnosticLocation {
                line: at,
                column: source[lines[at - 1]..source.floor_char_boundary(byte)]
                    .chars()
                    .count()
                    + 1,
            }),
            message,
            details: vec![format!("Code: {code}")],
        }
    };
    match layout(source) {
        Err((message, byte)) => vec![diagnostic(byte, "bibtex-syntax", message)],
        Ok(entries) => {
            let mut keys = std::collections::HashSet::new();
            entries
                .into_iter()
                .filter_map(|(entry, layout)| {
                    (!keys.insert(entry.key.to_ascii_lowercase())).then(|| {
                        diagnostic(
                            layout.bytes.start + entry.key_range.start,
                            "bibtex-duplicate-key",
                            format!("Duplicate citation key “{}”", entry.key),
                        )
                    })
                })
                .collect()
        }
    }
}

#[cfg(test)]
mod editor_tests {
    use super::*;

    #[test]
    fn bib_format_preserves_macros_values_comments_and_dependency_boundaries() {
        let source = "@string{j = \"Évariste\"}\n\n@misc{anchor, note=j}\n\n@misc{z, Year=2026,title = {A {Case}}}\n@misc{a, title=j # \" result\"}\n@inbook{child,crossref={z}}\n% File comments stay put.\n@book{other, title={B}, % keep\n publisher={X}}\n";
        let settings = EditorSettings {
            sort_entries: true,
            sort_fields: true,
            ..EditorSettings::default()
        };
        let formatted = format_database(source, settings).unwrap();
        assert!(formatted.find("@misc{a").unwrap() < formatted.find("@misc{z").unwrap());
        assert!(formatted.contains("title = {A {Case}},\n  Year = 2026,"));
        assert!(formatted.contains("title = j # \" result\""));
        assert!(formatted.ends_with("@book{other, title={B}, % keep\n publisher={X}}\n"));
        assert_eq!(format_database(&formatted, settings).unwrap(), formatted);
        assert!(lint_database(&formatted).is_empty());
    }

    #[test]
    fn bib_lint_locates_bad_syntax_and_duplicate_keys() {
        let source = "@misc{Z, title = {A}}\n@misc{z, title = {B}}\n";
        let duplicate = lint_database(source);
        assert_eq!(duplicate[0].location.unwrap().line, 2);
        let incomplete = "@misc{z, title = {É}";
        assert!(!lint_database(incomplete).is_empty());
        assert!(format_database(incomplete, EditorSettings::default()).is_err());
    }
}
