//! Literal TeX links, preview assets, and reference targets by source revision.
use std::{
    ops::{Range, RangeInclusive},
    path::{Path, PathBuf},
    sync::Arc,
};

use super::{AssetCallKind, PreviewAssetKind};
use crate::delimiters::TexDelimiterIndex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyKind {
    Label,
    Reference,
    Citation,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct KeySpan {
    pub(crate) bytes: Range<usize>,
    pub(crate) command: Range<usize>,
    pub(crate) kind: KeyKind,
}

/// The editor and rename review share command, literal and comment boundaries.
pub(crate) fn rename_keys(source: &str) -> Vec<KeySpan> {
    let mut keys = Vec::new();
    Index::scan(source, &TexDelimiterIndex::new(source), Some(&mut keys));
    keys.sort_unstable_by_key(|key| key.bytes.start);
    keys
}

#[derive(Default)]
pub(crate) struct Index {
    links: Vec<Link>,
    assets: Vec<Asset>,
    references: Vec<Reference>,
    citations: Vec<Citation>,
}

struct Link {
    bytes: Range<usize>,
    target: String,
}

pub(crate) struct Reference {
    pub(crate) bytes: Range<usize>,
    pub(crate) key: Arc<str>,
    pub(crate) kind: ReferenceKind,
}

pub(crate) struct Citation {
    pub(crate) byte_start: usize,
    pub(crate) byte_end: usize,
    pub(crate) keys: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReferenceKind {
    Ref,
    Eqref,
    Label,
    Other,
}

impl ReferenceKind {
    fn from_command(name: &str) -> Option<Self> {
        match name {
            "ref" => Some(Self::Ref),
            "eqref" => Some(Self::Eqref),
            "label" => Some(Self::Label),
            "refeq" | "autoref" | "pageref" | "nameref" => Some(Self::Other),
            _ => None,
        }
    }

    pub(crate) fn shows_number(self) -> bool {
        matches!(self, Self::Ref | Self::Eqref | Self::Label)
    }
}

pub(crate) struct Asset {
    pub(crate) kind: AssetCallKind,
    pub(crate) call_bytes: Range<usize>,
    pub(crate) literal_bytes: Range<usize>,
    pub(crate) value_bytes: Range<usize>,
    value: String,
}

impl Index {
    pub(crate) fn new(source: &str, syntax: &TexDelimiterIndex) -> Self {
        Self::scan(source, syntax, None)
    }

    fn scan(
        source: &str,
        syntax: &TexDelimiterIndex,
        mut rename: Option<&mut Vec<KeySpan>>,
    ) -> Self {
        let mut result = Self::default();
        for (start, at, name) in commands(source, syntax) {
            let citation = CitationCommand::from_name(name).or_else(|| {
                (rename.is_some() && name == "nocite").then_some(CitationCommand::OneGroup)
            });
            if let Some(citation) = citation {
                if let Some(citation) =
                    citation.parse(source, start, at, syntax, rename.as_deref_mut())
                    && name != "nocite"
                {
                    result.citations.push(citation);
                }
                continue;
            }
            if let Some(rename) = rename.as_deref_mut() {
                collect_reference_keys(source, syntax, start, at, name, rename);
            }
            let reference = ReferenceKind::from_command(name);
            if reference.is_none()
                && !matches!(name, "url" | "href" | "includegraphics" | "includepdf")
            {
                continue;
            }
            let mut next = at;
            if source.as_bytes().get(next) == Some(&b'*') {
                next += 1;
            }
            next = trivia(source, next, syntax);
            if reference.is_none() && source.as_bytes().get(next) == Some(&b'[') {
                let Some((_, end)) = group(source, next, b'[', syntax) else {
                    continue;
                };
                next = trivia(source, end, syntax);
            }
            let Some((value_bytes, end)) = group(source, next, b'{', syntax) else {
                continue;
            };
            if let Some(kind) = reference {
                let key = source[value_bytes].trim();
                if crate::tex::labels::literal_key(key) {
                    result.references.push(Reference {
                        bytes: start..end,
                        key: key.into(),
                        kind,
                    });
                }
                continue;
            }
            let Some(value) = literal(&source[value_bytes.clone()], name) else {
                continue;
            };
            if matches!(name, "url" | "href") {
                let end = if name == "href" {
                    let Some((_, end)) = group(source, trivia(source, end, syntax), b'{', syntax)
                    else {
                        continue;
                    };
                    end
                } else {
                    end
                };
                result.links.push(Link {
                    bytes: start..end,
                    target: value,
                });
            } else {
                result.assets.push(Asset {
                    kind: if name == "includegraphics" {
                        AssetCallKind::Image
                    } else {
                        AssetCallKind::Include
                    },
                    call_bytes: start..end,
                    literal_bytes: next..end,
                    value_bytes,
                    value,
                });
            }
        }
        result
            .citations
            .sort_unstable_by_key(|citation| citation.byte_end);
        result
    }

    pub(crate) fn link_at(&self, byte: usize) -> Option<&str> {
        let row = self.links.get(
            self.links
                .partition_point(|link| link.bytes.start <= byte)
                .checked_sub(1)?,
        )?;
        row.bytes.contains(&byte).then_some(row.target.as_str())
    }

    pub(crate) fn asset_at(&self, byte: usize) -> Option<&Asset> {
        let row = self.assets.get(
            self.assets
                .partition_point(|asset| asset.call_bytes.start <= byte)
                .checked_sub(1)?,
        )?;
        row.call_bytes.contains(&byte).then_some(row)
    }

    pub(crate) fn reference_at(&self, byte: usize) -> Option<&Reference> {
        let reference = self.references.get(
            self.references
                .partition_point(|reference| reference.bytes.start <= byte)
                .checked_sub(1)?,
        )?;
        reference.bytes.contains(&byte).then_some(reference)
    }

    pub(crate) fn references_ending_in(&self, bytes: RangeInclusive<usize>) -> &[Reference] {
        if bytes.is_empty() {
            return &[];
        }
        // A literal key contains no commands, so these spans cannot nest.
        // Both their start and end positions are in source order.
        let first = self
            .references
            .partition_point(|reference| reference.bytes.end < *bytes.start());
        let count = self.references[first..]
            .partition_point(|reference| reference.bytes.end <= *bytes.end());
        &self.references[first..first + count]
    }

    pub(crate) fn citations(&self) -> &[Citation] {
        &self.citations
    }
}

enum CitationCommand {
    OneGroup,
    SeveralGroups,
}

impl CitationCommand {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "cite" | "Cite" | "citet" | "Citet" | "citep" | "Citep" | "citealt" | "Citealt"
            | "citealp" | "Citealp" | "citeauthor" | "Citeauthor" | "citeyear" | "citeyearpar"
            | "parencite" | "Parencite" | "textcite" | "Textcite" | "autocite" | "Autocite"
            | "footcite" | "Footcite" | "footcitetext" | "smartcite" | "Smartcite"
            | "supercite" | "fullcite" | "footfullcite" | "citenum" | "citefullauthor" => {
                Some(Self::OneGroup)
            }
            "cites" | "Cites" | "parencites" | "Parencites" | "textcites" | "Textcites"
            | "autocites" | "Autocites" | "footcites" | "Footcites" | "footcitetexts"
            | "smartcites" | "Smartcites" | "supercites" => Some(Self::SeveralGroups),
            _ => None,
        }
    }

    fn parse(
        self,
        source: &str,
        byte_start: usize,
        at: usize,
        syntax: &TexDelimiterIndex,
        mut rename: Option<&mut Vec<KeySpan>>,
    ) -> Option<Citation> {
        let mut at = at + usize::from(source.as_bytes().get(at) == Some(&b'*'));
        if matches!(self, Self::SeveralGroups) {
            at = citation_notes(source, at, b'(', syntax)?;
        }
        let mut keys = Vec::new();
        loop {
            let content = citation_notes(source, at, b'[', syntax)?;
            let Some((range, end)) = group(source, content, b'{', syntax) else {
                break;
            };
            if let Some(rename) = rename.as_deref_mut() {
                collect_key_list(
                    source,
                    syntax,
                    range.clone(),
                    byte_start..end,
                    KeyKind::Citation,
                    rename,
                );
            }
            keys.extend(citation_keys(source, range, syntax)?);
            at = end;
            if matches!(self, Self::OneGroup) {
                break;
            }
        }
        (!keys.is_empty()).then_some(Citation {
            byte_start,
            byte_end: at,
            keys,
        })
    }
}

fn collect_reference_keys(
    source: &str,
    syntax: &TexDelimiterIndex,
    start: usize,
    at: usize,
    name: &str,
    keys: &mut Vec<KeySpan>,
) {
    let Some(spec) = ReferenceArguments::from_command(name) else {
        return;
    };
    for (range, end) in spec.groups(source, syntax, at) {
        let before = keys.len();
        let multiple = collect_key_list(source, syntax, range, start..end, spec.kind, keys);
        if multiple && !spec.list {
            keys.truncate(before);
        }
    }
}

struct ReferenceArguments {
    kind: KeyKind,
    opener: u8,
    count: usize,
    list: bool,
}

impl ReferenceArguments {
    fn from_command(name: &str) -> Option<Self> {
        use KeyKind::{Label, Reference};
        let (kind, opener, count) = match name {
            "label" => (Label, b'{', 1),
            "ref" | "eqref" | "refeq" | "autoref" | "pageref" | "nameref" | "cref" | "Cref"
            | "cpageref" | "Cpageref" | "vref" | "Vref" | "vpageref" | "labelcref"
            | "labelcpageref" => (Reference, b'{', 1),
            "crefrange" | "Crefrange" | "cpagerefrange" | "Cpagerefrange" => (Reference, b'{', 2),
            "hyperref" => (Reference, b'[', 1),
            _ => return None,
        };
        let list = matches!(
            name,
            "cref" | "Cref" | "cpageref" | "Cpageref" | "labelcref" | "labelcpageref"
        );
        Some(Self {
            kind,
            opener,
            count,
            list,
        })
    }

    fn groups<'a>(
        &self,
        source: &'a str,
        syntax: &'a TexDelimiterIndex,
        mut at: usize,
    ) -> impl Iterator<Item = (Range<usize>, usize)> + 'a {
        at += usize::from(source.as_bytes().get(at) == Some(&b'*'));
        let opener = self.opener;
        (0..self.count).scan(at, move |at, _| {
            let (range, end) = group(source, trivia(source, *at, syntax), opener, syntax)?;
            *at = end;
            Some((range, end))
        })
    }
}

/// TexLab needs to see one token for each key. A comma separates keys only
/// in a list command, and commas inside a balanced group stay with their key.
pub(crate) fn texlab_label_arguments(source: &str) -> (Vec<Range<usize>>, bool) {
    let syntax = TexDelimiterIndex::new(source);
    let mut ranges = Vec::<Range<usize>>::new();
    let mut root = false;
    let mut imports = crate::tex::magic::parse(source).map_or(true, |magic| magic.root.is_some());
    for (_, mut at, name) in commands(source, &syntax) {
        if name == "documentclass" {
            let arguments = trivia(source, at, &syntax);
            let class = group(source, arguments, b'[', &syntax)
                .map_or(arguments, |(_, end)| trivia(source, end, &syntax));
            if let Some((range, _)) = group(source, class, b'{', &syntax) {
                root |= source[range].trim() != "subfiles";
            }
        }
        imports |= matches!(
            name,
            "input"
                | "include"
                | "subfile"
                | "subfileinclude"
                | "import"
                | "subimport"
                | "includefrom"
                | "subincludefrom"
                | "inputfrom"
                | "subinputfrom"
                | "externaldocument"
                | "externalcitedocument"
        );
        let Some(spec) = ReferenceArguments::from_command(name) else {
            continue;
        };
        if spec.kind == KeyKind::Label
            && let Some((_, end)) = group(source, trivia(source, at, &syntax), b'[', &syntax)
        {
            at = end;
        }
        for (range, _) in spec.groups(source, &syntax, at) {
            if ranges.last().is_some_and(|last| last.end > range.start) {
                continue;
            }
            if spec.list {
                let mut start = range.start;
                let mut at = start;
                while at < range.end {
                    let ch = source[at..].chars().next().unwrap();
                    if ch == ',' && !syntax.ignored_at(at) {
                        ranges.push(start..at);
                        start = at + 1;
                    }
                    at = if let Some((_, end)) = group(source, at, b'{', &syntax) {
                        end
                    } else if ch == '\\' {
                        let next = at + ch.len_utf8();
                        next + source[next..].chars().next().map_or(0, char::len_utf8)
                    } else {
                        at + ch.len_utf8()
                    };
                }
                ranges.push(start..range.end);
            } else {
                ranges.push(range);
            }
        }
    }
    (ranges, root && !imports)
}

fn collect_key_list(
    source: &str,
    syntax: &TexDelimiterIndex,
    range: Range<usize>,
    command: Range<usize>,
    kind: KeyKind,
    keys: &mut Vec<KeySpan>,
) -> bool {
    let mut multiple = false;
    let mut at = range.start;
    while at < range.end {
        at = trivia(source, at, syntax).min(range.end);
        let start = at;
        let text = &source[start..range.end];
        at += text
            .find(|ch: char| ch == ',' || ch == '%' || ch.is_whitespace())
            .unwrap_or(text.len());
        let end = at;
        at = trivia(source, at, syntax).min(range.end);
        let terminal = at == range.end || source.as_bytes()[at] == b',';
        let key = &source[start..end];
        if terminal && key != "*" && crate::tex::labels::literal_key(key) {
            keys.push(KeySpan {
                bytes: start..end,
                command: command.clone(),
                kind,
            });
        }
        // Skip dynamic items at their own top-level comma. A comma inside
        // a macro argument or comment cannot expose another literal key.
        while at < range.end && source.as_bytes()[at] != b',' {
            let next = trivia(source, at, syntax).min(range.end);
            if next > at {
                at = next;
            } else if let Some((_, end)) = group(source, at, b'{', syntax) {
                at = end;
            } else if source.as_bytes()[at] == b'\\' {
                let end = control_word_end(source, at + 1);
                at = if end == at + 1 {
                    end + source[end..].chars().next().map_or(0, char::len_utf8)
                } else {
                    end
                };
            } else {
                at += source[at..].chars().next().unwrap().len_utf8();
            }
        }
        if at < range.end {
            multiple = true;
            at += 1;
        }
    }
    multiple
}

fn commands<'a>(
    source: &'a str,
    syntax: &'a TexDelimiterIndex,
) -> impl Iterator<Item = (usize, usize, &'a str)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        while let Some(relative) = source[at..].find('\\') {
            let start = at + relative;
            let name_start = start + 1;
            at = control_word_end(source, name_start);
            if at == name_start {
                at += source[at..].chars().next().map_or(0, char::len_utf8);
                continue;
            }
            if syntax.ignored_at(start) {
                continue;
            }
            let name = &source[name_start..at];
            if matches!(name, "string" | "meaning") {
                let token = trivia(source, at, syntax);
                let end = token + source[token..].chars().next().map_or(0, char::len_utf8);
                at = if source[token..].starts_with('\\') {
                    let command_end = control_word_end(source, end);
                    if command_end == end {
                        end + source[end..].chars().next().map_or(0, char::len_utf8)
                    } else {
                        command_end
                    }
                } else {
                    end
                };
                continue;
            }
            if name == "detokenize"
                && let Some((_, end)) = group(source, trivia(source, at, syntax), b'{', syntax)
            {
                at = end;
                continue;
            }
            return Some((start, at, name));
        }
        None
    })
}

fn control_word_end(source: &str, start: usize) -> usize {
    source[start..]
        .find(|c: char| !c.is_ascii_alphabetic() && c != '@')
        .map_or(source.len(), |offset| start + offset)
}

fn citation_notes(
    source: &str,
    mut at: usize,
    open: u8,
    syntax: &TexDelimiterIndex,
) -> Option<usize> {
    at = trivia(source, at, syntax);
    for _ in 0..2 {
        if source.as_bytes().get(at) != Some(&open) {
            break;
        }
        let (_, end) = group(source, at, open, syntax)?;
        at = trivia(source, end, syntax);
    }
    Some(at)
}

fn citation_keys(
    source: &str,
    range: Range<usize>,
    syntax: &TexDelimiterIndex,
) -> Option<Vec<String>> {
    use std::borrow::Cow;

    let raw = &source[range.clone()];
    let mut key_list = Cow::Borrowed(raw);
    if raw.contains('%') {
        let mut cleaned = String::with_capacity(raw.len());
        let mut start = range.start;
        while let Some(offset) = source[start..range.end].find('%') {
            let comment = start + offset;
            if !syntax.ignored_at(comment) {
                return None;
            }
            cleaned.push_str(&source[start..comment]);
            start = source[comment..range.end]
                .find(['\r', '\n'])
                .map_or(range.end, |end| comment + end);
        }
        cleaned.push_str(&source[start..range.end]);
        key_list = Cow::Owned(cleaned);
    }
    key_list
        .split(',')
        .map(str::trim)
        .map(|key| (key != "*" && crate::tex::labels::literal_key(key)).then(|| key.to_owned()))
        .collect()
}

impl Asset {
    pub(crate) fn resolve(
        &self,
        source_path: &Path,
        workspace_root: &Path,
    ) -> Option<(PreviewAssetKind, PathBuf)> {
        let root =
            super::canonicalize_existing_prefix(&super::lexically_normalize(workspace_root)?);
        let source_path =
            super::canonicalize_existing_prefix(&super::lexically_normalize(source_path)?);
        if !source_path.starts_with(&root) {
            return None;
        }
        let mut candidates: Vec<(PreviewAssetKind, PathBuf)> = Vec::new();
        let mut values = vec![self.value.clone()];
        if Path::new(&self.value).extension().is_none() && self.kind == AssetCallKind::Image {
            values = ["pdf", "png", "jpg", "jpeg", "webp", "gif", "bmp", "tiff"]
                .into_iter()
                .map(|extension| format!("{}.{extension}", self.value))
                .collect();
        }
        for value in &values {
            let Some(kind) = super::preview_asset_kind(value) else {
                continue;
            };
            if self.kind == AssetCallKind::Include && kind != PreviewAssetKind::Pdf {
                continue;
            }
            let target = Path::new(value);
            for candidate in if target.is_absolute() {
                vec![super::canonicalize_existing_prefix(
                    &super::lexically_normalize(target)?,
                )]
            } else {
                [source_path.parent()?.join(target), root.join(target)]
                    .into_iter()
                    .filter_map(|path| super::lexically_normalize(&path))
                    .map(|path| super::canonicalize_existing_prefix(&path))
                    .collect()
            } {
                if candidate.starts_with(&root)
                    && candidate.is_file()
                    && !candidates.iter().any(|(_, path)| path == &candidate)
                {
                    candidates.push((kind, candidate));
                }
            }
        }
        // Avoid opening the wrong file when TeX's compile directory or graphics
        // search paths would be needed to distinguish multiple literal matches.
        (candidates.len() == 1).then(|| candidates.pop().unwrap())
    }
}

fn trivia(source: &str, mut at: usize, syntax: &TexDelimiterIndex) -> usize {
    loop {
        let previous = at;
        while let Some(ch) = source[at..].chars().next().filter(|ch| ch.is_whitespace()) {
            at += ch.len_utf8();
        }
        if source.as_bytes().get(at) == Some(&b'%') && syntax.ignored_at(at) {
            at = source[at..]
                .find('\n')
                .map_or(source.len(), |offset| at + offset + 1);
        }
        if at == previous {
            return at;
        }
    }
}

fn group(
    source: &str,
    at: usize,
    open: u8,
    syntax: &TexDelimiterIndex,
) -> Option<(Range<usize>, usize)> {
    if source.as_bytes().get(at) != Some(&open) {
        return None;
    }
    let pair = syntax.pair_at(at)?;
    (pair[0] == (at..at + 1)).then_some((at + 1..pair[1].start, pair[1].end))
}

fn literal(source: &str, command: &str) -> Option<String> {
    let mut result = String::new();
    let mut chars = source.trim().chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            let escaped = chars.next()?;
            if !matches!(escaped, '%' | '#' | '&' | '_' | '{' | '}' | ' ' | '~') {
                return None;
            }
            result.push(escaped);
        } else {
            let parameter = ch == '#'
                && (command != "url" && chars.clone().next().is_some_and(|ch| ch.is_ascii_digit()));
            if ch.is_control()
                || matches!(ch, '{' | '}')
                || ch == '#' && (!matches!(command, "url" | "href") || parameter)
            {
                return None;
            }
            result.push(ch);
        }
    }
    (!result.is_empty()).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn citation_calls_keep_literal_keys_notes_and_final_byte_endpoints() {
        let source = r"α \citep*[see][p. 3]{evans,% comment
 cartan} \textcites(pre)(post){a}[p. 4]{b}
% \cite{comment}
\verb|\cite{literal}| \\cite{escaped} \string\cite{string}
\detokenize{\cite{detokenized}} \nocite{hidden} \cite{\generated} \citeauthor{末}";
        let index = Index::new(source, &TexDelimiterIndex::new(source));
        let collected: Vec<_> = index
            .citations()
            .iter()
            .map(|call| (&source[..call.byte_end], call.keys.as_slice()))
            .collect();
        let [(first, first_keys), (multi, multi_keys), (last, last_keys)] = collected.as_slice()
        else {
            panic!("unexpected citation calls: {collected:?}");
        };
        assert!(first.ends_with("cartan}"));
        assert_eq!(*first_keys, ["evans", "cartan"]);
        assert!(multi.ends_with("[p. 4]{b}"));
        assert_eq!(*multi_keys, ["a", "b"]);
        assert_eq!(*last, source);
        assert_eq!(*last_keys, ["末"]);
    }

    #[test]
    fn references_cover_the_literal_command_and_key_across_trivia() {
        let source = "α \\eqref{eq:energy}; \\ref* % gap\n {sec:result}\n\\label{def:result} \\pageref{p:page}\n% \\ref{ignored}\n\\verb|\\label{verbatim}|\n\\ref{\\built}";
        let index = Index::new(source, &TexDelimiterIndex::new(source));
        let reference = index.reference_at(source.find("eqref").unwrap()).unwrap();
        assert_eq!(&source[reference.bytes.clone()], "\\eqref{eq:energy}");
        assert_eq!(&*reference.key, "eq:energy");
        assert_eq!(reference.kind, ReferenceKind::Eqref);
        for (key, kind) in [
            ("sec:result", ReferenceKind::Ref),
            ("def:result", ReferenceKind::Label),
            ("p:page", ReferenceKind::Other),
        ] {
            let reference = index.reference_at(source.find(key).unwrap()).unwrap();
            assert_eq!(&*reference.key, key);
            assert_eq!(reference.kind, kind);
        }
        for ignored in ["ignored", "verbatim", "built"] {
            assert!(index.reference_at(source.find(ignored).unwrap()).is_none());
        }
        assert!(index.reference_at(source.find(';').unwrap()).is_none());
    }

    #[test]
    fn tex_links_resolve_literal_targets_and_ignore_comments_macros_and_verbatim() {
        let source = "你好 \\href{https://example.com/a\\_b?x=1\\&y=2}{Readable label} \\url{https://example.org/%20}\n% \\url{https://wrong.test}\n\\verb|\\url{https://wrong.test}|\n\\href{\\computed}{Dynamic}\n";
        let index = Index::new(source, &TexDelimiterIndex::new(source));
        assert_eq!(
            index.link_at(source.find("Readable").unwrap()),
            Some("https://example.com/a_b?x=1&y=2")
        );
        assert_eq!(
            index.link_at(source.find("example.org").unwrap()),
            Some("https://example.org/%20")
        );
        for marker in ["wrong.test", "Dynamic"] {
            assert!(index.link_at(source.find(marker).unwrap()).is_none());
        }
    }

    #[test]
    fn tex_asset_targets_support_options_and_unique_extensionless_workspace_files() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("figures")).unwrap();
        std::fs::write(root.path().join("figures/plot.pdf"), b"pdf fixture").unwrap();
        let source = "\\includegraphics[width=.5\\textwidth]{figures/plot}\n\\includepdf[pages=-]{figures/plot.pdf}\n";
        let index = Index::new(source, &TexDelimiterIndex::new(source));
        for at in [
            source.find("figures/plot").unwrap(),
            source.rfind("figures/plot").unwrap(),
        ] {
            let asset = index.asset_at(at).unwrap();
            assert_eq!(
                asset.resolve(&root.path().join("main.tex"), root.path()),
                Some((
                    PreviewAssetKind::Pdf,
                    root.path().join("figures/plot.pdf").canonicalize().unwrap()
                ))
            );
        }
        std::fs::write(root.path().join("figures/plot.png"), b"png fixture").unwrap();
        assert!(
            index
                .asset_at(source.find("figures/plot").unwrap())
                .unwrap()
                .resolve(&root.path().join("main.tex"), root.path())
                .is_none()
        );
    }

    #[test]
    fn tex_href_accepts_literal_fragments_without_expanding_macro_parameters() {
        let source = "\\href{https://example.com/#section}{Anchor} \\href{https://example.com/#1}{Parameter}";
        let index = Index::new(source, &TexDelimiterIndex::new(source));
        assert_eq!(
            index.link_at(source.find("Anchor").unwrap()),
            Some("https://example.com/#section")
        );
        assert_eq!(index.link_at(source.find("Parameter").unwrap()), None);
    }

    #[test]
    fn tex_asset_targets_reject_dynamic_external_and_verbatim_paths() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("outside.pdf"), b"outside").unwrap();
        let source = format!(
            "\\includegraphics{{{}/outside.pdf}}\n\\includegraphics{{\\dynamic}}\n\\begin{{verbatim}}\n\\includegraphics{{figure.pdf}}\n\\end{{verbatim}}\n",
            outside.path().display()
        );
        let index = Index::new(&source, &TexDelimiterIndex::new(&source));
        assert!(
            index
                .asset_at(source.find("outside.pdf").unwrap())
                .unwrap()
                .resolve(&root.path().join("main.tex"), root.path())
                .is_none()
        );
        assert!(index.asset_at(source.find("dynamic").unwrap()).is_none());
        assert!(index.asset_at(source.find("figure.pdf").unwrap()).is_none());
    }
}
