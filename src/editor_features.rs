//! Pure syntax-backed models for richer editor interactions.
//!
//! Public positions in this module are character indices. Typst's syntax tree
//! uses byte offsets internally, so conversions stay at this boundary instead
//! of leaking UTF-8 details into UI state.

use std::{
    fmt,
    path::{Component, Path, PathBuf},
};

pub(crate) mod tex_targets;

use typst_syntax::{
    LinkedNode, Source, SyntaxKind,
    ast::{self, AstNode},
};

const IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tif", "tiff",
];

/// The Typst construct which owns a literal preview target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AssetCallKind {
    Image,
    Include,
}

/// The kind of binary asset that the preview loader should request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PreviewAssetKind {
    Image,
    Pdf,
}

/// A literal image or PDF path belonging to the Typst call under the cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LiteralAssetTarget {
    pub(crate) call_kind: AssetCallKind,
    pub(crate) asset_kind: PreviewAssetKind,
    /// Range of the whole call (without markup's leading `#`).
    pub(crate) call_range: std::ops::Range<usize>,
    /// Range of the quoted string, including its quote characters.
    pub(crate) literal_range: std::ops::Range<usize>,
    /// Range of the string's source payload, excluding its quote characters.
    pub(crate) value_range: std::ops::Range<usize>,
    pub(crate) resolved_path: PathBuf,
}

/// Find a literal `image("…")` or `include "…"` target in the real Typst
/// expression under `char_cursor`.
///
/// Plain markup which merely resembles a call is never returned. The first
/// positional argument must be a string literal, its extension must be
/// previewable, and the resolved path must remain below `workspace_root`.
/// Typst-style leading-slash paths are resolved from the workspace root;
/// other paths are resolved from the current source file's directory.
#[cfg(test)]
pub(crate) fn literal_asset_target_at(
    source: &str,
    char_cursor: usize,
    source_path: &Path,
    workspace_root: &Path,
) -> Option<LiteralAssetTarget> {
    let cursor = char_to_byte(source, char_cursor)?;
    let parsed = Source::detached(source);
    let root = LinkedNode::new(parsed.root());
    find_literal_asset(&root, source, cursor, source_path, workspace_root)
}

pub(crate) fn find_literal_asset(
    node: &LinkedNode<'_>,
    source: &str,
    cursor: usize,
    source_path: &Path,
    workspace_root: &Path,
) -> Option<LiteralAssetTarget> {
    if !contains_byte(node.range(), cursor) {
        return None;
    }

    // Prefer the innermost call when calls happen to be nested.
    if let Some(target) = node
        .children()
        .find_map(|child| find_literal_asset(&child, source, cursor, source_path, workspace_root))
    {
        return Some(target);
    }

    let (call_kind, literal) = literal_asset_argument(node)?;
    let literal_range = literal.range();
    if literal_range.end < literal_range.start + 2 {
        return None;
    }
    let value = literal.get().cast::<ast::Str>()?.get();
    let asset_kind = preview_asset_kind(&value)?;
    let resolved_path = resolve_asset_path(workspace_root, source_path, &value)?;

    Some(LiteralAssetTarget {
        call_kind,
        asset_kind,
        call_range: byte_range_to_char(source, node.range()),
        literal_range: byte_range_to_char(source, literal_range.clone()),
        value_range: byte_range_to_char(source, literal_range.start + 1..literal_range.end - 1),
        resolved_path,
    })
}

fn literal_asset_argument<'a>(node: &LinkedNode<'a>) -> Option<(AssetCallKind, LinkedNode<'a>)> {
    match node.kind() {
        SyntaxKind::FuncCall => {
            let call = node.get().cast::<ast::FuncCall>()?;
            let ast::Expr::Ident(callee) = call.callee() else {
                return None;
            };
            let call_kind = match callee.as_str() {
                "image" => AssetCallKind::Image,
                // `include` is normally a language construct rather than a
                // FuncCall, but accepting the AST form keeps this helper valid
                // if the parser exposes call syntax in an embedded code mode.
                "include" => AssetCallKind::Include,
                _ => return None,
            };
            let args = node
                .children()
                .find(|child| child.kind() == SyntaxKind::Args)?;
            let mut literal = None;
            for argument in args.children().filter(|child| !child.kind().is_trivia()) {
                let Some(argument_ast) = argument.get().cast::<ast::Arg>() else {
                    continue;
                };
                match argument_ast {
                    ast::Arg::Named(_) => {}
                    ast::Arg::Pos(ast::Expr::Str(_)) => {
                        literal = Some(argument);
                        break;
                    }
                    ast::Arg::Pos(_) | ast::Arg::Spread(_) => return None,
                }
            }
            let literal = literal?;
            Some((call_kind, literal))
        }
        SyntaxKind::ModuleInclude => {
            let include = node.get().cast::<ast::ModuleInclude>()?;
            if !matches!(include.source(), ast::Expr::Str(_)) {
                return None;
            }
            let literal = node
                .children()
                .find(|child| child.kind() == SyntaxKind::Str)?;
            Some((AssetCallKind::Include, literal))
        }
        _ => None,
    }
}

fn preview_asset_kind(target: &str) -> Option<PreviewAssetKind> {
    if target.is_empty()
        || target.contains('\0')
        || target.contains('\\')
        || url::Url::parse(target).is_ok()
    {
        return None;
    }
    let extension = Path::new(target).extension()?.to_str()?;
    if extension.eq_ignore_ascii_case("pdf") {
        Some(PreviewAssetKind::Pdf)
    } else if IMAGE_EXTENSIONS
        .iter()
        .any(|known| extension.eq_ignore_ascii_case(known))
    {
        Some(PreviewAssetKind::Image)
    } else {
        None
    }
}

fn resolve_asset_path(root: &Path, source_path: &Path, target: &str) -> Option<PathBuf> {
    let root = canonicalize_existing_prefix(&lexically_normalize(root)?);
    let source_path = canonicalize_existing_prefix(&lexically_normalize(source_path)?);
    if !source_path.starts_with(&root) {
        return None;
    }

    let target = Path::new(target);
    let candidate = if target.is_absolute() {
        root.join(path_without_root(target)?)
    } else {
        source_path.parent()?.join(target)
    };
    let candidate = canonicalize_existing_prefix(&lexically_normalize(&candidate)?);
    candidate.starts_with(&root).then_some(candidate)
}

fn path_without_root(path: &Path) -> Option<PathBuf> {
    let mut relative = PathBuf::new();
    for component in path.components() {
        match component {
            Component::RootDir => {}
            Component::Normal(component) => relative.push(component),
            Component::CurDir => {}
            Component::ParentDir | Component::Prefix(_) => return None,
        }
    }
    Some(relative)
}

fn lexically_normalize(path: &Path) -> Option<PathBuf> {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(Component::RootDir.as_os_str()),
            Component::CurDir => {}
            Component::Normal(component) => normalized.push(component),
            Component::ParentDir => {
                if !normalized.pop() {
                    return None;
                }
            }
        }
    }
    Some(normalized)
}

/// Canonicalize every existing component and retain a normalized missing tail.
/// This catches an existing symlink which would otherwise escape the workspace
/// while still allowing a not-yet-created target to be represented.
fn canonicalize_existing_prefix(path: &Path) -> PathBuf {
    let mut prefix = path;
    let mut missing = Vec::new();
    loop {
        if let Ok(mut canonical) = prefix.canonicalize() {
            for component in missing.iter().rev() {
                canonical.push(component);
            }
            return lexically_normalize(&canonical).unwrap_or(canonical);
        }
        let Some(name) = prefix.file_name() else {
            return path.to_path_buf();
        };
        missing.push(name.to_os_string());
        let Some(parent) = prefix.parent() else {
            return path.to_path_buf();
        };
        prefix = parent;
    }
}

/// Kind of context represented by a sticky editor row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StickyContextKind {
    Heading { level: usize },
    LetBinding,
    Function,
    Block,
}

/// One source line kept at the top of the editor to explain current context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StickyContextRow {
    pub(crate) kind: StickyContextKind,
    /// One-based source line.
    pub(crate) line: usize,
    /// Character position of the first non-whitespace source character.
    pub(crate) char_index: usize,
    /// One-based source line whose top pushes this context out of the overlay.
    /// A value past the final source line means the context lasts to EOF.
    pub(crate) end_line: usize,
    /// Trimmed, otherwise verbatim original source line.
    pub(crate) text: String,
}

/// Derive document heading ancestry and enclosing lexical scopes at a source
/// character position. The returned order is outermost to innermost.
#[cfg(test)]
pub(crate) fn sticky_context_rows(source: &str, char_position: usize) -> Vec<StickyContextRow> {
    let parsed = Source::detached(source);
    let mut char_starts = Vec::with_capacity(source.len().saturating_add(1));
    char_starts.push(0);
    char_starts.extend(
        source
            .char_indices()
            .map(|(byte, character)| byte + character.len_utf8()),
    );
    let regions = context_regions(&parsed, source);
    StickyContextQuery::new(&regions, &char_starts).rows(char_position)
}

/// Revision-derived regions shared by folding and sticky context. Byte ranges
/// retain syntax boundaries; rows retain physical source lines and scalar offsets.
#[derive(Debug, Clone)]
pub(crate) struct ContextRegion {
    pub(crate) range: std::ops::Range<usize>,
    pub(crate) rows: Vec<StickyContextRow>,
}

/// A reusable sticky-context view over one revision-cached structural index.
/// Queries map prepared character offsets into regions without rebuilding a
/// line map, cloning source text, or walking/parsing the syntax tree again.
pub(crate) struct StickyContextQuery<'a> {
    regions: &'a [ContextRegion],
    char_starts: &'a [usize],
}

impl<'a> StickyContextQuery<'a> {
    pub(crate) fn new(regions: &'a [ContextRegion], char_starts: &'a [usize]) -> Self {
        Self {
            regions,
            char_starts,
        }
    }

    /// Derive document heading ancestry and enclosing lexical scopes at a
    /// character position without rebuilding revision-derived source data.
    pub(crate) fn rows(&self, char_position: usize) -> Vec<StickyContextRow> {
        let Some(byte_position) = self.char_starts.get(char_position).copied() else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        for region in self.regions {
            if region.range.contains(&byte_position) {
                push_unique_context_rows(&mut rows, region.rows.iter().cloned());
            }
        }
        rows
    }
}

pub(crate) fn context_regions(parsed: &Source, source: &str) -> Vec<ContextRegion> {
    let root = LinkedNode::new(parsed.root());
    let lines = LineMap::new(source);
    let all = root
        .children()
        .filter_map(|node| {
            (node.kind() == SyntaxKind::Heading)
                .then(|| {
                    node.get()
                        .cast::<ast::Heading>()
                        .map(|heading| (node.offset(), heading.depth().get()))
                })
                .flatten()
        })
        .collect::<Vec<_>>();
    let mut regions: Vec<ContextRegion> = Vec::new();
    let mut active: Vec<(usize, usize)> = Vec::new();
    // Only root-document headings establish section ancestry. Headings inside
    // content values or function bodies are local content, not document peers.
    for (index, &(offset, level)) in all.iter().enumerate() {
        while active
            .last()
            .is_some_and(|&(_, old_level)| old_level >= level)
        {
            let (old, _) = active.pop().unwrap();
            regions[old].range.end = offset;
            regions[old].rows[0].end_line = lines.line_index_at(offset) + 1;
        }
        active.push((index, level));
        regions.push(ContextRegion {
            range: offset..source.len() + 1,
            rows: vec![context_row(
                source,
                &lines,
                offset,
                lines.starts.len() + 1,
                StickyContextKind::Heading { level },
            )],
        });
    }
    collect_scope_regions(&root, source, &lines, &mut regions);
    regions.retain(|region| !region.rows.is_empty());
    regions.sort_by_key(|r| {
        (
            r.rows[0].line,
            std::cmp::Reverse(r.rows[0].end_line),
            r.range.start,
        )
    });
    regions
}

/// Native TeX uses the same structural regions as embedded TeX, without asking
/// a Typst parser to interpret TeX commands. Called once per source revision.
pub(crate) fn tex_context_regions(
    source: &str,
    ignored: &[std::ops::Range<usize>],
) -> Vec<ContextRegion> {
    let lines = LineMap::new(source);
    let mut regions = Vec::new();
    for region in crate::embedded_structure::tex_regions(source, ignored) {
        let end_line = if region.heading_level.is_some() && region.range.end < source.len() {
            lines.line_index_at(region.range.end) + 1
        } else {
            lines.line_index_at(region.range.end.saturating_sub(1)) + 2
        };
        let first_line = lines.line_index_at(region.range.start);
        let line = &source[lines.line_range(source, first_line)];
        let declaration = [
            "\\newcommand",
            "\\renewcommand",
            "\\providecommand",
            "\\DeclareRobustCommand",
            "\\NewDocumentCommand",
            "\\RenewDocumentCommand",
            "\\ProvideDocumentCommand",
            "\\DeclareDocumentCommand",
            "\\newenvironment",
            "\\renewenvironment",
            "\\NewDocumentEnvironment",
            "\\RenewDocumentEnvironment",
            "\\def",
            "\\gdef",
            "\\edef",
            "\\xdef",
        ]
        .iter()
        .any(|name| {
            line.trim_start()
                .strip_prefix(name)
                .is_some_and(|tail| !tail.chars().next().is_some_and(char::is_alphabetic))
        });
        let kind = region.heading_level.map_or(
            if declaration {
                StickyContextKind::Function
            } else {
                StickyContextKind::Block
            },
            |level| StickyContextKind::Heading { level },
        );
        let row = context_row(source, &lines, region.range.start, end_line, kind);
        if row.line + 1 >= end_line {
            continue;
        }
        let mut range = region.range;
        let fragment = &source[range.clone()];
        let closed = if fragment.starts_with('{') {
            fragment.ends_with('}')
        } else if fragment.starts_with("\\[") {
            fragment.ends_with("\\]")
        } else if fragment.starts_with("$$") {
            fragment.len() >= 4 && fragment.ends_with("$$")
        } else if fragment.starts_with("\\begin") {
            fragment
                .find('{')
                .and_then(|start| {
                    let tail = &fragment[start + 1..];
                    tail.find('}')
                        .map(|end| fragment.ends_with(&format!("\\end{{{}}}", &tail[..end])))
                })
                .unwrap_or(false)
        } else {
            false
        };
        if range.end == source.len() && (region.heading_level.is_some() || !closed) {
            range.end += 1;
        }
        regions.push(ContextRegion {
            range,
            rows: vec![row],
        });
    }
    regions.sort_by_key(|region| {
        (
            region.rows[0].line,
            std::cmp::Reverse(region.rows[0].end_line),
            region.range.start,
        )
    });
    regions
}

fn collect_scope_regions(
    node: &LinkedNode<'_>,
    source: &str,
    lines: &LineMap,
    regions: &mut Vec<ContextRegion>,
) {
    // No descendant of a single-line node can establish a multi-line scope.
    // Root heading ancestry is handled separately, before entering this walk.
    if node.get().children().len() == 0 || !node_spans_multiple_lines(node, lines) {
        return;
    }
    let kind = match node.kind() {
        SyntaxKind::LetBinding => node
            .get()
            .cast::<ast::LetBinding>()
            .map(|binding| match binding.kind() {
                ast::LetBindingKind::Closure(_) => StickyContextKind::Function,
                ast::LetBindingKind::Normal(_) => StickyContextKind::LetBinding,
            }),
        SyntaxKind::Closure => Some(StickyContextKind::Function),
        SyntaxKind::CodeBlock
        | SyntaxKind::ContentBlock
        | SyntaxKind::SetRule
        | SyntaxKind::ShowRule
        | SyntaxKind::ModuleImport
        | SyntaxKind::ModuleInclude
        | SyntaxKind::Contextual
        | SyntaxKind::Conditional
        | SyntaxKind::WhileLoop
        | SyntaxKind::ForLoop
        | SyntaxKind::FuncCall
        | SyntaxKind::Parenthesized
        | SyntaxKind::Array
        | SyntaxKind::Dict
        | SyntaxKind::Raw
        | SyntaxKind::Equation => Some(StickyContextKind::Block),
        _ => None,
    };
    if let Some(kind) = kind {
        let end_line = lines.line_index_at(node.range().end.saturating_sub(1)) + 2;
        let context = match node.kind() {
            SyntaxKind::LetBinding | SyntaxKind::Closure => {
                declaration_header_rows(node, source, lines, end_line, kind)
            }
            _ => vec![context_row(source, lines, node.offset(), end_line, kind)],
        };
        regions.push(ContextRegion {
            range: node.range(),
            rows: context,
        });
    }

    if node.kind() == SyntaxKind::FuncCall
        && let Some(literal) = crate::highlight::embedded_literal(node, source)
    {
        append_embedded_regions(
            source,
            lines,
            literal.payload_range,
            literal.language,
            literal.quoted,
            regions,
        );
    } else if node.kind() == SyntaxKind::Raw {
        let language = node
            .children()
            .find(|child| child.kind() == SyntaxKind::RawLang)
            .and_then(|child| match child.leaf_text().as_str() {
                "md" | "markdown" => Some(crate::highlight::EmbeddedLanguage::Markdown),
                "tex" | "latex" => Some(crate::highlight::EmbeddedLanguage::TexText),
                _ => None,
            });
        if let Some(language) = language
            && let Some(payload) = crate::highlight::literal_payload_range(node)
        {
            append_embedded_regions(source, lines, payload, language, false, regions);
        }
    }
    for child in node.children() {
        collect_scope_regions(&child, source, lines, regions);
    }
}

fn append_embedded_regions(
    source: &str,
    lines: &LineMap,
    payload: std::ops::Range<usize>,
    language: crate::highlight::EmbeddedLanguage,
    quoted: bool,
    regions: &mut Vec<ContextRegion>,
) {
    if quoted {
        let range = payload.start.saturating_sub(1)..(payload.end + 1).min(source.len());
        let end_line = lines.line_index_at(range.end.saturating_sub(1)) + 2;
        let row = context_row(
            source,
            lines,
            range.start,
            end_line,
            StickyContextKind::Block,
        );
        if row.line + 1 < end_line {
            regions.push(ContextRegion {
                range,
                rows: vec![row],
            });
        }
    }
    for region in
        crate::embedded_structure::literal_regions(&source[payload.clone()], language, quoted)
    {
        let range = payload.start + region.range.start..payload.start + region.range.end;
        let end_line = if region.heading_level.is_some() && range.end < payload.end {
            lines.line_index_at(range.end) + 1
        } else {
            lines.line_index_at(range.end.saturating_sub(1)) + 2
        };
        let kind = region
            .heading_level
            .map_or(StickyContextKind::Block, |level| {
                StickyContextKind::Heading { level }
            });
        let row = context_row(source, lines, range.start, end_line, kind);
        if row.line + 1 < end_line {
            regions.push(ContextRegion {
                range,
                rows: vec![row],
            });
        }
    }
}

fn node_spans_multiple_lines(node: &LinkedNode<'_>, lines: &LineMap) -> bool {
    lines.line_index_at(node.offset()) < lines.line_index_at(node.range().end.saturating_sub(1))
}

fn push_unique_context_rows(
    rows: &mut Vec<StickyContextRow>,
    candidates: impl IntoIterator<Item = StickyContextRow>,
) {
    for row in candidates {
        if rows
            .iter()
            .any(|existing| existing.line == row.line && existing.char_index == row.char_index)
        {
            continue;
        }
        rows.push(row);
    }
}

/// Return every non-empty logical line in a declaration header. The body-start
/// line belongs to the header because it carries the `=` and, for block
/// bodies, the opening delimiter. Later body lines deliberately stay out of
/// sticky context.
fn declaration_header_rows(
    node: &LinkedNode<'_>,
    source: &str,
    lines: &LineMap,
    end_line: usize,
    kind: StickyContextKind,
) -> Vec<StickyContextRow> {
    let header_end = declaration_body_start(node)
        .unwrap_or_else(|| node.range().end.saturating_sub(1))
        .min(source.len().saturating_sub(1));
    let first_line = lines.line_index_at(node.offset());
    let last_line = lines.line_index_at(header_end);
    (first_line..=last_line)
        .filter_map(|line| {
            let row = context_row_for_line(source, lines, line, end_line, kind);
            (!row.text.is_empty()).then_some(row)
        })
        .collect()
}

fn declaration_body_start(node: &LinkedNode<'_>) -> Option<usize> {
    let body = match node.kind() {
        SyntaxKind::LetBinding => {
            let binding = node.get().cast::<ast::LetBinding>()?;
            match binding.kind() {
                ast::LetBindingKind::Closure(_) => node
                    .get()
                    .children()
                    .find_map(|child| child.cast::<ast::Closure>())?
                    .body()
                    .to_untyped(),
                ast::LetBindingKind::Normal(_) => binding.init()?.to_untyped(),
            }
        }
        SyntaxKind::Closure => node.get().cast::<ast::Closure>()?.body().to_untyped(),
        _ => return None,
    };
    linked_descendant_offset(node, body)
}

fn linked_descendant_offset(
    node: &LinkedNode<'_>,
    target: &typst_syntax::SyntaxNode,
) -> Option<usize> {
    if std::ptr::eq(node.get(), target) {
        return Some(node.offset());
    }
    node.children()
        .find_map(|child| linked_descendant_offset(&child, target))
}

fn context_row(
    source: &str,
    lines: &LineMap,
    byte_position: usize,
    end_line: usize,
    kind: StickyContextKind,
) -> StickyContextRow {
    let line_index = lines.line_index_at(byte_position);
    context_row_for_line(source, lines, line_index, end_line, kind)
}

fn context_row_for_line(
    source: &str,
    lines: &LineMap,
    line_index: usize,
    end_line: usize,
    kind: StickyContextKind,
) -> StickyContextRow {
    let range = lines.line_range(source, line_index);
    let line_source = &source[range.clone()];
    let leading = line_source.len() - line_source.trim_start().len();
    StickyContextRow {
        kind,
        line: line_index + 1,
        char_index: lines.char_starts[line_index] + line_source[..leading].chars().count(),
        end_line,
        text: line_source.trim().to_owned(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TableKind {
    Table,
    Grid,
}

impl TableKind {
    pub(crate) fn callee(self) -> &'static str {
        match self {
            Self::Table => "table",
            Self::Grid => "grid",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PreservedTableOption {
    name: String,
    source: String,
}

mod math_table;
mod table;
mod tex_table;
pub(crate) use math_table::{MathTable, MathTableKind, math_table_at, math_table_in_source};
pub(crate) use table::{CellPosition, TableAxis, TableSelection};
pub(crate) use tex_table::{TableSelectionUpdate, TexTable, TexTableIndex, tex_table_at};

/// A conservative, rectangular table/grid model suitable for direct editing.
///
/// Cell strings are Typst markup from inside their original `[...]` blocks.
/// Content blocks preserve their markup, including inline function calls. Named non-structural options are
/// kept as exact argument source and re-emitted unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EditableTable {
    pub(crate) kind: TableKind,
    pub(crate) source_range: std::ops::Range<usize>,
    pub(crate) columns: usize,
    pub(crate) cells: Vec<Vec<String>>,
    cell_options: std::collections::BTreeMap<(usize, usize), table::CellOptions>,
    options: Vec<PreservedTableOption>,
    rules: Vec<(usize, String)>,
    rules_revision: u64,
    original_columns: usize,
    columns_were_explicit: bool,
    column_widths: Option<Vec<String>>,
    indentation: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceEdit {
    pub(crate) range: std::ops::Range<usize>,
    pub(crate) replacement: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TableEditError {
    InvalidSpan,
    OccupiedSpan,
    TooLarge,
    ZeroColumns,
    NonRectangular {
        row: usize,
        expected: usize,
        actual: usize,
    },
    InvalidOption(String),
    DynamicCell {
        row: usize,
        column: usize,
    },
}

impl fmt::Display for TableEditError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSpan => formatter
                .write_str("the span must fit inside the table without overlapping another span"),
            Self::OccupiedSpan => formatter
                .write_str("clear neighbouring cells and their styling before expanding this span"),
            Self::TooLarge => {
                formatter.write_str("the visual editor supports up to 4,096 cells and 128 columns")
            }
            Self::ZeroColumns => formatter.write_str("a table must have at least one column"),
            Self::NonRectangular {
                row,
                expected,
                actual,
            } => write!(
                formatter,
                "table row {} has {actual} cells; expected {expected}",
                row + 1
            ),
            Self::InvalidOption(message) => formatter.write_str(message),
            Self::DynamicCell { row, column } => write!(
                formatter,
                "table cell at row {}, column {} is not static Typst markup",
                row + 1,
                column + 1
            ),
        }
    }
}

impl std::error::Error for TableEditError {}

/// Find the innermost statically editable `table(...)` or `grid(...)` call
/// under a character cursor.
///
/// The parser deliberately refuses spreads, dynamic positional expressions,
/// computed/inherited column counts, unsupported structural helpers, malformed syntax, comments
/// between arguments, and incomplete final rows. Returning `None` guarantees
/// that opening and cancelling an editor can never discard unsupported source.
pub(crate) fn editable_table_at(source: &str, char_cursor: usize) -> Option<EditableTable> {
    let cursor = char_to_byte(source, char_cursor)?;
    let parsed = Source::detached(source);
    editable_table_in_source(&parsed, cursor)
}

pub(crate) fn table_insertion_prefix(source: &str, char_cursor: usize) -> Option<&'static str> {
    let byte = char_to_byte(source, char_cursor)?;
    if source.is_empty() {
        return Some("#");
    }
    let parsed = Source::detached(source);
    let node = LinkedNode::new(parsed.root())
        .leaf_at(byte, typst_syntax::Side::After)
        .or_else(|| LinkedNode::new(parsed.root()).leaf_at(byte, typst_syntax::Side::Before))?;
    if node.kind() == SyntaxKind::Str && byte < node.range().end {
        return None;
    }
    node.mode_after()?;
    // Incomplete expressions can leave trailing whitespace under the markup
    // root (e.g. `#let t = |`). Probe a literal call at the insertion point so
    // the parser, rather than whitespace heuristics, decides if a hash is needed.
    let probe = "table(columns: 1)";
    let candidate = format!("{}{probe}{}", &source[..byte], &source[byte..]);
    let code = editable_table_at(&candidate, char_cursor + 1)
        .is_some_and(|table| table.source_range == (char_cursor..char_cursor + probe.len()));
    Some(if code { "" } else { "#" })
}

pub(crate) fn editable_table_in_source(parsed: &Source, cursor: usize) -> Option<EditableTable> {
    let source = parsed.text();
    if cursor > source.len() || !source.is_char_boundary(cursor) {
        return None;
    }
    let root = LinkedNode::new(parsed.root());
    // Markup's sigil belongs to the following call. Resolve it before walking
    // so a nested `#table` cannot accidentally select an enclosing table.
    let cursor = if source[cursor..].starts_with('#') {
        cursor + 1
    } else {
        cursor
    };
    find_editable_table(&root, source, cursor).flatten()
}

// The outer Option distinguishes "no table here" from a table whose geometry
// is unsupported. Never fall back to editing its enclosing table.
fn find_editable_table(
    node: &LinkedNode<'_>,
    source: &str,
    cursor: usize,
) -> Option<Option<EditableTable>> {
    if !contains_byte(node.range(), cursor) {
        return None;
    }
    if let Some(table) = node
        .children()
        .find_map(|child| find_editable_table(&child, source, cursor))
    {
        return Some(table);
    }
    let call = node.get().cast::<ast::FuncCall>()?;
    let ast::Expr::Ident(callee) = call.callee() else {
        return None;
    };
    matches!(callee.as_str(), "table" | "grid").then(|| parse_editable_table(node, source))
}

fn parse_editable_table(node: &LinkedNode<'_>, source: &str) -> Option<EditableTable> {
    if node.kind() != SyntaxKind::FuncCall || has_descendant_kind(node, SyntaxKind::Error) {
        return None;
    }
    let call = node.get().cast::<ast::FuncCall>()?;
    let ast::Expr::Ident(callee) = call.callee() else {
        return None;
    };
    let kind = match callee.as_str() {
        "table" => TableKind::Table,
        "grid" => TableKind::Grid,
        _ => return None,
    };
    let args = node
        .children()
        .find(|child| child.kind() == SyntaxKind::Args)?;
    if has_descendant_kind(&args, SyntaxKind::LineComment)
        || has_descendant_kind(&args, SyntaxKind::BlockComment)
    {
        return None;
    }

    let mut columns = 1usize;
    let mut columns_were_explicit = false;
    let mut column_widths = None;
    let mut options = Vec::new();
    let mut flat_cells = Vec::new();
    let mut saw_cell = false;
    let mut rules = Vec::new();
    let mut implicit_rules = false;

    for argument in args.children().filter(|child| !child.kind().is_trivia()) {
        let Some(argument_ast) = argument.get().cast::<ast::Arg>() else {
            continue;
        };
        match argument_ast {
            ast::Arg::Named(named) => {
                // Reordering named arguments around positional cells can subtly
                // alter malformed or future syntax, so keep the supported form
                // deliberately canonical.
                if saw_cell {
                    return None;
                }
                let name = named.name().as_str();
                if name == "columns" {
                    if columns_were_explicit {
                        return None;
                    }
                    columns = literal_column_count(named.expr())?;
                    if columns > 128 {
                        return None;
                    }
                    columns_were_explicit = true;
                    column_widths = table::parse_column_widths(&argument, source);
                }
                options.push(PreservedTableOption {
                    name: name.to_owned(),
                    source: source.get(argument.range())?.to_owned(),
                });
            }
            ast::Arg::Pos(_) => {
                if !columns_were_explicit && table_cell_is_computed(&argument) {
                    return None;
                }
                if flat_cells.len() >= 4096 {
                    return None;
                }
                saw_cell = true;
                if let Some(axis) = table::rule_axis(&argument, kind) {
                    let explicit = table::rule_has_explicit_position(&argument, axis);
                    if !explicit
                        && (axis == TableAxis::Vertical
                            || !flat_cells.len().is_multiple_of(columns))
                    {
                        return None;
                    }
                    implicit_rules |= !explicit;
                    rules.push((
                        flat_cells.len() / columns,
                        source.get(argument.range())?.to_owned(),
                    ));
                } else {
                    flat_cells.push(table::parse_cell(&argument, source, kind)?);
                }
            }
            ast::Arg::Spread(_) => return None,
        }
    }

    // An implicit rule's placement depends on the runtime occupancy cursor.
    // Do not guess it from positional argument count when spans are present.
    if implicit_rules
        && flat_cells
            .iter()
            .any(|(_, options)| options.colspan > 1 || options.rowspan > 1)
    {
        return None;
    }
    if !columns_were_explicit && inherited_table_columns(node, kind) {
        return None;
    }
    let (cells, cell_options) = table::place_cells(columns, flat_cells)?;
    for (row, _) in &mut rules {
        if *row == cells.len() {
            *row = usize::MAX;
        }
    }
    let source_range = byte_range_to_char(source, node.range());
    let line_start = source[..node.offset()]
        .rfind('\n')
        .map_or(0, |newline| newline + 1);
    let indentation = source[line_start..node.offset()]
        .chars()
        .take_while(|character| character.is_whitespace())
        .collect();

    Some(EditableTable {
        kind,
        source_range,
        columns,
        cells,
        cell_options,
        options,
        rules,
        rules_revision: 0,
        original_columns: columns,
        columns_were_explicit,
        column_widths,
        indentation,
    })
}

// Reuse the parsed cell AST instead of reparsing every cell on each caret query.
fn table_cell_is_computed(node: &LinkedNode<'_>) -> bool {
    matches!(node.kind(), SyntaxKind::Hash | SyntaxKind::MathIdent)
        || node.children().any(|child| table_cell_is_computed(&child))
}

fn inherited_table_columns(node: &LinkedNode<'_>, kind: TableKind) -> bool {
    let mut branch = node;
    while let Some(parent) = branch.parent() {
        if matches!(parent.kind(), SyntaxKind::Markup | SyntaxKind::Code) {
            for sibling in parent
                .children()
                .take_while(|child| child.offset() < branch.offset())
            {
                let Some(rule) = sibling.get().cast::<ast::SetRule>() else {
                    continue;
                };
                let ast::Expr::Ident(target) = rule.target() else {
                    continue;
                };
                if target.as_str() == kind.callee()
                    && rule.args().items().any(|argument| {
                        matches!(argument, ast::Arg::Named(named)
                            if named.name().as_str() == "columns"
                                && literal_column_count(named.expr()) != Some(1))
                    })
                {
                    return true;
                }
            }
        }
        branch = parent;
    }
    false
}

fn literal_column_count(expression: ast::Expr<'_>) -> Option<usize> {
    match expression {
        ast::Expr::Int(value) => usize::try_from(value.get()).ok().filter(|count| *count > 0),
        ast::Expr::Auto(_) | ast::Expr::Numeric(_) => Some(1),
        ast::Expr::Array(array) => {
            let mut count = 0usize;
            for item in array.items() {
                match item {
                    ast::ArrayItem::Pos(_) => count += 1,
                    ast::ArrayItem::Spread(_) => return None,
                }
            }
            (count > 0).then_some(count)
        }
        _ => None,
    }
}

fn has_unsupported_cell_content(node: &LinkedNode<'_>) -> bool {
    matches!(
        node.kind(),
        SyntaxKind::Error
            | SyntaxKind::LetBinding
            | SyntaxKind::ModuleImport
            | SyntaxKind::ModuleInclude
            | SyntaxKind::Spread
    ) || node
        .children()
        .any(|child| has_unsupported_cell_content(&child))
}

fn has_descendant_kind(node: &LinkedNode<'_>, kind: SyntaxKind) -> bool {
    node.kind() == kind
        || node
            .children()
            .any(|child| has_descendant_kind(&child, kind))
}

impl EditableTable {
    pub(crate) fn row_count(&self) -> usize {
        self.cells.len()
    }

    /// Append an empty row while preserving the model's rectangular shape.
    pub(crate) fn add_row(&mut self) {
        if !self.can_add_row() {
            return;
        }
        self.cells.push(vec![String::new(); self.columns]);
    }

    /// Remove one row. Empty tables remain a valid, lossless representation.
    pub(crate) fn remove_row(&mut self, row: usize) -> bool {
        if row >= self.cells.len() {
            return false;
        }
        self.cells.remove(row);
        self.rules_revision = self.rules_revision.wrapping_add(1);
        for (at, _) in &mut self.rules {
            if *at != usize::MAX {
                *at -= usize::from(*at > row);
            }
        }
        self.cell_options = std::mem::take(&mut self.cell_options)
            .into_iter()
            .filter_map(|((r, c), mut options)| {
                if r == row {
                    return None;
                }
                if r < row && r + options.rowspan > row {
                    options.rowspan -= 1;
                }
                Some(((r - usize::from(r > row), c), options))
            })
            .collect();
        true
    }

    /// Append an empty column to every row.
    pub(crate) fn add_column(&mut self) {
        if !self.can_add_column() {
            return;
        }
        self.columns += 1;
        for row in &mut self.cells {
            row.push(String::new());
        }
        if let Some(widths) = &mut self.column_widths {
            widths.push("auto".into());
            self.write_column_widths();
        }
    }

    /// Remove the last column, refusing a zero-column table.
    pub(crate) fn remove_column(&mut self) -> bool {
        if self.columns <= 1 {
            return false;
        }
        self.columns -= 1;
        self.cell_options.retain(|&(_, c), options| {
            if c >= self.columns {
                return false;
            }
            options.colspan = options.colspan.min(self.columns - c);
            true
        });
        for row in &mut self.cells {
            row.pop();
        }
        if let Some(widths) = &mut self.column_widths {
            widths.pop();
            self.write_column_widths();
        }
        true
    }

    /// Serialize a bounded draft while preserving unvalidated option expressions
    /// and dynamic cell markup. Grid Apply validates the complete call before
    /// replacing the original document.
    pub(crate) fn render_source_draft(&self) -> Result<String, TableEditError> {
        self.validate_geometry()?;
        let child_indent = format!("{}  ", self.indentation);
        let mut arguments = Vec::new();
        let mut emitted_columns = false;
        for option in &self.options {
            if option.name == "columns" {
                emitted_columns = true;
                if self.columns == self.original_columns {
                    arguments.push(option.source.trim().to_owned());
                } else {
                    arguments.push(format!("columns: {}", self.columns));
                }
            } else {
                arguments.push(option.source.trim().to_owned());
            }
        }
        if !emitted_columns && (self.columns != 1 || self.columns_were_explicit) {
            arguments.insert(0, format!("columns: {}", self.columns));
        }
        let owners = self.cell_owners()?;
        for (r, row) in self.cells.iter().enumerate() {
            arguments.extend(
                self.rules
                    .iter()
                    .filter(|(at, _)| *at == r)
                    .map(|(_, rule)| rule.clone()),
            );
            for (c, cell) in row.iter().enumerate() {
                if owners[r][c] != (r, c) {
                    continue;
                }
                if let Some(options) = self.cell_options.get(&(r, c)) {
                    let mut args: Vec<String> = options
                        .options
                        .iter()
                        .map(|option| option.source.clone())
                        .collect();
                    if options.colspan > 1 {
                        args.push(format!("colspan: {}", options.colspan));
                    }
                    if options.rowspan > 1 {
                        args.push(format!("rowspan: {}", options.rowspan));
                    }
                    if !args.is_empty() {
                        arguments.push(format!(
                            "{}.cell({})[{cell}]",
                            self.kind.callee(),
                            args.join(", ")
                        ));
                        continue;
                    }
                }
                arguments.push(format!("[{cell}]"));
            }
        }

        arguments.extend(
            self.rules
                .iter()
                .filter(|(at, _)| *at >= self.row_count())
                .map(|(_, rule)| rule.clone()),
        );
        if arguments.is_empty() {
            return Ok(format!("{}()", self.kind.callee()));
        }
        let mut rendered = format!("{}(\n", self.kind.callee());
        for argument in arguments {
            rendered.push_str(&child_indent);
            rendered.push_str(&argument);
            rendered.push_str(",\n");
        }
        rendered.push_str(&self.indentation);
        rendered.push(')');
        Ok(rendered)
    }

    /// Render a validated grid replacement, preserving named options verbatim.
    pub(crate) fn render_replacement(&self) -> Result<String, TableEditError> {
        self.validate()?;
        let rendered = self.render_source_draft()?;
        let parsed = Source::detached(format!("#{rendered}"));
        if has_descendant_kind(&LinkedNode::new(parsed.root()), SyntaxKind::Error) {
            return Err(TableEditError::InvalidOption(
                "Finish the table's option expressions before applying".into(),
            ));
        }
        Ok(rendered)
    }

    pub(crate) fn source_edit(&self) -> Result<SourceEdit, TableEditError> {
        Ok(SourceEdit {
            range: self.source_range.clone(),
            replacement: self.render_replacement()?,
        })
    }

    fn validate_geometry(&self) -> Result<(), TableEditError> {
        if self.columns == 0 {
            return Err(TableEditError::ZeroColumns);
        }
        if self.columns > 128 || self.cells.len().saturating_mul(self.columns) > 4096 {
            return Err(TableEditError::TooLarge);
        }
        for (row_index, row) in self.cells.iter().enumerate() {
            if row.len() != self.columns {
                return Err(TableEditError::NonRectangular {
                    row: row_index,
                    expected: self.columns,
                    actual: row.len(),
                });
            }
        }
        self.cell_owners()?;
        Ok(())
    }

    fn validate(&self) -> Result<(), TableEditError> {
        self.validate_geometry()?;
        for option in self
            .options
            .iter()
            .chain(self.cell_options.values().flat_map(|cell| &cell.options))
        {
            if !is_single_table_option(option) {
                return Err(TableEditError::InvalidOption(format!(
                    "Enter one Typst expression for {} before applying",
                    option.name
                )));
            }
        }
        for (row, cells) in self.cells.iter().enumerate() {
            for (column, cell) in cells.iter().enumerate() {
                if !is_static_cell_source(cell) {
                    return Err(TableEditError::DynamicCell { row, column });
                }
            }
        }
        Ok(())
    }
}

/// Draft fields may contain incomplete input, but Apply must not allow a
/// field to escape its argument and change other table/cell options.
fn is_single_table_option(option: &PreservedTableOption) -> bool {
    let wrapper = format!("#table({})", option.source);
    let parsed = Source::detached(&wrapper);
    let root = LinkedNode::new(parsed.root());
    let Some(node) = find_first_kind(&root, SyntaxKind::FuncCall) else {
        return false;
    };
    if node.range() != (1..wrapper.len()) || has_descendant_kind(&root, SyntaxKind::Error) {
        return false;
    }
    let Some(call) = node.get().cast::<ast::FuncCall>() else {
        return false;
    };
    let mut arguments = call.args().items();
    matches!(arguments.next(), Some(ast::Arg::Named(named)) if named.name().as_str() == option.name)
        && arguments.next().is_none()
}

fn is_static_cell_source(cell: &str) -> bool {
    let wrapper = format!("#table([{cell}])");
    let parsed = Source::detached(&wrapper);
    let root = LinkedNode::new(parsed.root());
    let Some(table) = find_first_kind(&root, SyntaxKind::FuncCall) else {
        return false;
    };
    if table.range() != (1..wrapper.len()) {
        return false;
    }
    let Some(args) = table
        .children()
        .find(|child| child.kind() == SyntaxKind::Args)
    else {
        return false;
    };
    if args
        .get()
        .cast::<ast::Args>()
        .is_none_or(|args| args.items().count() != 1)
    {
        return false;
    }
    let mut positional = args.children().filter_map(|child| {
        let ast::Arg::Pos(ast::Expr::ContentBlock(_)) = child.get().cast::<ast::Arg>()? else {
            return None;
        };
        Some(child)
    });
    let Some(content) = positional.next() else {
        return false;
    };
    positional.next().is_none()
        && !has_descendant_kind(&table, SyntaxKind::Error)
        && !has_unsupported_cell_content(&content)
}

fn find_first_kind<'a>(node: &LinkedNode<'a>, kind: SyntaxKind) -> Option<LinkedNode<'a>> {
    if node.kind() == kind {
        return Some(node.clone());
    }
    node.children()
        .find_map(|child| find_first_kind(&child, kind))
}

fn contains_byte(range: std::ops::Range<usize>, byte: usize) -> bool {
    range.start <= byte && byte < range.end
}

fn char_to_byte(source: &str, character: usize) -> Option<usize> {
    if character == source.chars().count() {
        return Some(source.len());
    }
    source.char_indices().nth(character).map(|(byte, _)| byte)
}

fn byte_to_char(source: &str, byte: usize) -> usize {
    source[..byte].chars().count()
}

fn byte_range_to_char(source: &str, range: std::ops::Range<usize>) -> std::ops::Range<usize> {
    byte_to_char(source, range.start)..byte_to_char(source, range.end)
}

struct LineMap {
    starts: Vec<usize>,
    char_starts: Vec<usize>,
}

impl LineMap {
    fn new(source: &str) -> Self {
        let mut starts = vec![0];
        let mut char_starts = vec![0];
        for (character, (byte, ch)) in source.char_indices().enumerate() {
            if ch == '\n' {
                starts.push(byte + 1);
                char_starts.push(character + 1);
            }
        }
        Self {
            starts,
            char_starts,
        }
    }

    fn line_index_at(&self, byte: usize) -> usize {
        self.starts.partition_point(|start| *start <= byte) - 1
    }

    fn line_range(&self, source: &str, line: usize) -> std::ops::Range<usize> {
        let start = self.starts[line];
        let end = self
            .starts
            .get(line + 1)
            .copied()
            .map_or(source.len(), |next| next.saturating_sub(1));
        start..end
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn native_tex_regions(source: &str) -> Vec<ContextRegion> {
        tex_context_regions(source, &crate::delimiters::tex_ignored_ranges(source))
    }

    #[test]
    fn native_tex_contexts_cover_sections_environments_definitions_and_eof() {
        let source = "\\section{Outer}\n\\subsection{Inner}\n\\begin{align}\n α+β\n\\end{align}\n\\newcommand{\\identity}[1]{\n #1\n}\n\\section*{Next}\ntext";
        let regions = native_tex_regions(source);
        let starts = source
            .char_indices()
            .map(|(byte, _)| byte)
            .chain([source.len()])
            .collect::<Vec<_>>();
        let query = StickyContextQuery::new(&regions, &starts);
        let within = |text: &str| source[..source.find(text).unwrap()].chars().count();
        let math = query.rows(within("α+β"));
        assert_eq!(
            math.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(),
            vec!["\\section{Outer}", "\\subsection{Inner}", "\\begin{align}"]
        );
        let definition = query.rows(within("#1"));
        assert_eq!(definition.last().unwrap().kind, StickyContextKind::Function);
        assert!(definition.last().unwrap().text.starts_with("\\newcommand"));
        assert_eq!(
            query
                .rows(source.chars().count())
                .iter()
                .map(|row| row.text.as_str())
                .collect::<Vec<_>>(),
            vec!["\\section*{Next}"]
        );
        assert!(
            regions
                .iter()
                .all(|region| region.rows[0].line + 1 < region.rows[0].end_line)
        );
    }

    #[test]
    fn native_tex_ignored_sections_do_not_end_real_section_ancestry() {
        let source = "\\section{Real}\n% \\section{Comment}\n\\newcommand{\\fake}{\\section{Macro}}\n\\begin{BVerbatim}\n\\section{Literal}\n{fake group}\n\\end{BVerbatim}\n\\begin{comment}\n\\section{Hidden}\n\\end{comment}\n\\lstinline|\\section{Inline}|\nbody";
        let regions = native_tex_regions(source);
        let headings = regions
            .iter()
            .filter(|region| matches!(region.rows[0].kind, StickyContextKind::Heading { .. }))
            .collect::<Vec<_>>();
        assert_eq!(headings.len(), 1);
        assert_eq!(headings[0].range.end, source.len() + 1);
        assert!(
            regions
                .iter()
                .all(|region| !region.rows[0].text.contains("Literal")
                    && !region.rows[0].text.contains("Hidden"))
        );
    }

    #[test]
    fn native_tex_finished_and_unfinished_environments_have_distinct_eof_context() {
        for (source, expected) in [
            ("\\begin{equation}\nx", true),
            ("\\begin{equation}\nx\n\\end{equation}", false),
        ] {
            let regions = native_tex_regions(source);
            assert_eq!(
                regions
                    .iter()
                    .any(|region| region.range.contains(&source.len())),
                expected
            );
        }
    }

    #[test]
    fn embedded_markdown_and_tex_share_folding_and_sticky_source_positions() {
        for source in [
            "#cmarker.render(`\n# Parent\nbody\n## Child\nαβ\n# Next\ntail\n`)",
            "#cmarker.render(markdown: \"\n# Parent\nbody\n## Child\nαβ\n# Next\ntail\n\")",
            "```md\n# Parent\nbody\n## Child\nαβ\n# Next\ntail\n```",
            "#mitext(`\n\\section{Parent}\nbody\n\\subsection{Child}\nαβ\n\\section{Next}\ntail\n`)",
            "#mitext(input: \"\n\\\\section{Parent}\nbody\n\\\\subsection{Child}\nαβ\n\\\\section{Next}\ntail\n\")",
            "```tex\n\\section{Parent}\nbody\n\\subsection{Child}\nαβ\n\\section{Next}\ntail\n```",
        ] {
            let rows = sticky_context_rows(source, char_at(source, "αβ"));
            assert!(
                rows.iter().any(|r| r.text.contains("Parent")),
                "{source}: {rows:?}"
            );
            assert!(
                rows.iter().any(|r| r.text.contains("Child")),
                "{source}: {rows:?}"
            );
            assert!(!rows.iter().any(|r| r.text.contains("Next")));
            let next_line = source[..source.find("Next").unwrap()].lines().count();
            for row in rows
                .iter()
                .filter(|r| r.text.contains("Parent") || r.text.contains("Child"))
            {
                assert_eq!(row.end_line, next_line, "{source}");
                assert_eq!(source.chars().nth(row.char_index), row.text.chars().next());
            }
        }
    }

    #[test]
    fn escaped_newlines_do_not_create_phantom_physical_rows() {
        let source = r##"#cmarker.render("# Parent\nbody\n## Child\ntext")"##;
        let regions = context_regions(&Source::detached(source), source);
        assert!(regions.is_empty());
    }

    fn char_at(source: &str, needle: &str) -> usize {
        byte_to_char(source, source.find(needle).expect("test needle must exist"))
    }

    #[test]
    fn asset_target_detects_real_calls_and_reports_character_ranges() {
        let root = Path::new("/workspace");
        let path = Path::new("/workspace/chapters/main.typ");
        let source = "é #image(\"../assets/figure.PNG\", width: 2cm)";

        let target = literal_asset_target_at(source, char_at(source, "figure"), path, root)
            .expect("literal image target");

        assert_eq!(target.call_kind, AssetCallKind::Image);
        assert_eq!(target.asset_kind, PreviewAssetKind::Image);
        assert_eq!(
            &source[target.call_range_bytes_for_test(source)],
            "image(\"../assets/figure.PNG\", width: 2cm)"
        );
        assert_eq!(
            &source[target.literal_range_bytes_for_test(source)],
            "\"../assets/figure.PNG\""
        );
        assert_eq!(
            &source[target.value_range_bytes_for_test(source)],
            "../assets/figure.PNG"
        );
        assert_eq!(
            target.resolved_path,
            PathBuf::from("/workspace/assets/figure.PNG")
        );
    }

    #[test]
    fn asset_target_supports_literal_module_include_and_root_relative_paths() {
        let source = "#include \"/exports/report.pdf\"";
        let target = literal_asset_target_at(
            source,
            char_at(source, "report"),
            Path::new("/workspace/main.typ"),
            Path::new("/workspace"),
        )
        .unwrap();

        assert_eq!(target.call_kind, AssetCallKind::Include);
        assert_eq!(target.asset_kind, PreviewAssetKind::Pdf);
        assert_eq!(
            target.resolved_path,
            PathBuf::from("/workspace/exports/report.pdf")
        );
    }

    #[test]
    fn asset_target_accepts_named_options_before_the_literal_but_not_a_dynamic_first_position() {
        let root = Path::new("/workspace");
        let path = Path::new("/workspace/main.typ");
        let named_first = "#image(width: 4cm, \"figure.webp\")";
        assert_eq!(
            literal_asset_target_at(named_first, char_at(named_first, "image"), path, root,)
                .unwrap()
                .resolved_path,
            PathBuf::from("/workspace/figure.webp")
        );

        let dynamic_first = "#image(path, \"fallback.png\")";
        assert!(
            literal_asset_target_at(dynamic_first, char_at(dynamic_first, "image"), path, root,)
                .is_none()
        );
    }

    #[test]
    fn asset_target_ignores_markup_lookalikes_and_non_target_calls() {
        for source in [
            "image(\"figure.png\")",
            "#figure(image: \"figure.png\")",
            "#other(\"figure.png\")",
        ] {
            assert!(
                literal_asset_target_at(
                    source,
                    char_at(source, "figure"),
                    Path::new("/workspace/main.typ"),
                    Path::new("/workspace"),
                )
                .is_none(),
                "unexpected target for {source:?}"
            );
        }
    }

    #[test]
    fn asset_target_rejects_dynamic_urls_extensions_and_workspace_escape() {
        let cases = [
            "#image(path)",
            "#image(\"https://example.com/a.png\")",
            "#image(\"data:image/png;base64,abc.png\")",
            "#image(\"notes.txt\")",
            "#image(\"../../outside.png\")",
            "#include (\"report.pdf\" + suffix)",
        ];
        for source in cases {
            let cursor = source
                .chars()
                .position(|character| character != '#')
                .unwrap();
            assert!(
                literal_asset_target_at(
                    source,
                    cursor,
                    Path::new("/workspace/chapters/main.typ"),
                    Path::new("/workspace"),
                )
                .is_none(),
                "unexpected target for {source:?}"
            );
        }
    }

    #[test]
    fn asset_target_rejects_a_source_document_outside_the_workspace() {
        let source = "#image(\"figure.png\")";
        assert!(
            literal_asset_target_at(
                source,
                char_at(source, "figure"),
                Path::new("/other/main.typ"),
                Path::new("/workspace"),
            )
            .is_none()
        );
    }

    #[cfg(unix)]
    #[test]
    fn asset_target_rejects_existing_symlink_escape() {
        use std::os::unix::fs::symlink;

        let workspace = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("secret.png"), b"not really an image").unwrap();
        symlink(outside.path(), workspace.path().join("escape")).unwrap();
        let source_path = workspace.path().join("main.typ");
        fs::write(&source_path, "#image(\"escape/secret.png\")").unwrap();

        assert!(
            literal_asset_target_at(
                "#image(\"escape/secret.png\")",
                10,
                &source_path,
                workspace.path(),
            )
            .is_none()
        );
    }

    #[test]
    fn sticky_rows_track_heading_hierarchy_and_nested_scopes() {
        let source = "= First section\nintro\n== Old subsection\ntext\n== Current subsection\n#let render(body) = {\n  let local = {\n    body\n  }\n}\n";
        let rows = sticky_context_rows(source, char_at(source, "body\n"));

        assert_eq!(
            rows.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(),
            [
                "= First section",
                "== Current subsection",
                "#let render(body) = {",
                "let local = {",
            ]
        );
        assert_eq!(
            rows.iter().map(|row| row.kind).collect::<Vec<_>>(),
            [
                StickyContextKind::Heading { level: 1 },
                StickyContextKind::Heading { level: 2 },
                StickyContextKind::Function,
                StickyContextKind::LetBinding,
            ]
        );
        assert_eq!(
            rows.iter().map(|row| row.line).collect::<Vec<_>>(),
            [1, 5, 6, 7]
        );
        assert_eq!(rows[2].char_index, char_at(source, "#let render"));
    }

    #[test]
    fn sticky_rows_replace_sibling_and_descendant_headings() {
        let source = "= One\n== One A\n=== One A i\n== One B\ntext\n= Two\nend";
        let one_b = sticky_context_rows(source, char_at(source, "text"));
        assert_eq!(
            one_b
                .iter()
                .map(|row| row.text.as_str())
                .collect::<Vec<_>>(),
            ["= One", "== One B"]
        );
        let two = sticky_context_rows(source, char_at(source, "end"));
        assert_eq!(
            two.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(),
            ["= Two"]
        );
    }

    #[test]
    fn sticky_rows_ignore_headings_nested_in_content_values() {
        let source =
            "= Document\n#let fragment = [\n  == Not a document section\n  nested\n]\nafter";
        let rows = sticky_context_rows(source, char_at(source, "after"));
        assert_eq!(
            rows.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(),
            ["= Document"]
        );
    }

    #[test]
    fn sticky_rows_use_character_positions_for_unicode_source() {
        let source = "= Héading\n#let f() = {\n  世界\n}";
        let rows = sticky_context_rows(source, char_at(source, "世界"));
        assert_eq!(rows[0].char_index, 0);
        assert_eq!(rows[1].char_index, "= Héading\n".chars().count());
        assert_eq!(rows[1].line, 2);
    }

    #[test]
    fn sticky_rows_include_a_standalone_block_and_stop_after_it() {
        let source = "= Section\n#for item in values {\n  item\n}\nafter";
        let inside = sticky_context_rows(source, char_at(source, "  item"));
        assert_eq!(
            inside
                .iter()
                .map(|row| row.text.as_str())
                .collect::<Vec<_>>(),
            ["= Section", "#for item in values {"]
        );
        assert_eq!(inside[1].kind, StickyContextKind::Block);

        let after = sticky_context_rows(source, char_at(source, "after"));
        assert_eq!(
            after
                .iter()
                .map(|row| row.text.as_str())
                .collect::<Vec<_>>(),
            ["= Section"]
        );
        assert!(sticky_context_rows(source, source.chars().count() + 1).is_empty());
    }

    #[test]
    fn sticky_rows_expand_a_multiline_definition_header() {
        let source = "#let a(\n  b,\n  c,\n) = 2\nnext";
        let rows = sticky_context_rows(source, char_at(source, "2"));

        assert_eq!(
            rows.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(),
            ["#let a(", "b,", "c,", ") = 2"]
        );
        assert_eq!(
            rows.iter().map(|row| row.line).collect::<Vec<_>>(),
            [1, 2, 3, 4]
        );
        assert!(
            rows.iter()
                .all(|row| row.kind == StickyContextKind::Function)
        );
        assert_eq!(rows[0].char_index, char_at(source, "#let a"));
        assert_eq!(rows[1].char_index, char_at(source, "b,"));
        assert_eq!(rows[2].char_index, char_at(source, "c,"));
        assert_eq!(rows[3].char_index, char_at(source, ") = 2"));
    }

    #[test]
    fn sticky_rows_stop_a_multiline_function_header_at_its_body() {
        let source = "#let render(\n  body,\n) = {\n  let ordinary = 1\n  body\n}\nafter";
        let rows = sticky_context_rows(source, char_at(source, "  body\n}"));

        assert_eq!(
            rows.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(),
            ["#let render(", "body,", ") = {"]
        );
        assert_eq!(
            rows.iter().map(|row| row.line).collect::<Vec<_>>(),
            [1, 2, 3]
        );
        assert!(!rows.iter().any(|row| row.text.contains("ordinary")));
        assert_eq!(
            rows.iter()
                .map(|row| row.line)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            rows.len(),
            "the LetBinding, Closure, and CodeBlock nodes must not duplicate header lines"
        );
    }

    #[test]
    fn sticky_rows_stack_nested_multiline_headers_without_body_lines() {
        let source = "#let outer(\n  x,\n) = {\n  let ordinary = 1\n  #let inner(\n    y,\n  ) = {\n    y\n  }\n}";
        let rows = sticky_context_rows(source, char_at(source, "    y\n"));

        assert_eq!(
            rows.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(),
            ["#let outer(", "x,", ") = {", "#let inner(", "y,", ") = {",]
        );
        assert_eq!(
            rows.iter().map(|row| row.line).collect::<Vec<_>>(),
            [1, 2, 3, 5, 6, 7]
        );
        assert!(!rows.iter().any(|row| row.text == "let ordinary = 1"));
        assert!(!rows.iter().any(|row| row.text == "y"));
    }

    #[test]
    fn sticky_multiline_header_indices_remain_character_based_with_unicode() {
        let source = "  #let café(\n    世界,\n  ) = {\n    世界\n  }";
        let rows = sticky_context_rows(source, char_at(source, "    世界\n"));

        assert_eq!(
            rows.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(),
            ["#let café(", "世界,", ") = {"]
        );
        assert_eq!(rows[0].char_index, char_at(source, "#let café"));
        assert_eq!(rows[1].char_index, char_at(source, "世界,"));
        assert_eq!(rows[2].char_index, char_at(source, ") = {"));
    }

    #[test]
    fn sticky_rows_exclude_single_line_code_but_keep_headings() {
        for statement in [
            "#let answer = 42",
            "#set text(size: 12pt)",
            "#show heading: emph",
        ] {
            let source = format!("= Section\n{statement}\nafter");
            let rows = sticky_context_rows(&source, char_at(&source, statement));
            assert_eq!(
                rows.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(),
                ["= Section"],
                "single-line statement became sticky: {statement}"
            );
        }
    }

    #[test]
    fn sticky_rows_include_multiline_rules_calls_and_raw_blocks() {
        for (source, needle, expected) in [
            (
                "#set text(\n  size: 12pt,\n)\nafter",
                "size: 12pt",
                "#set text(",
            ),
            (
                "#show heading: it => [\n  #emph(it.body)\n]\nafter",
                "#emph",
                "#show heading: it => [",
            ),
            (
                "#figure(\n  image(\"plot.png\"),\n)\nafter",
                "image",
                "#figure(",
            ),
            ("```rust\nfn main() {\n}\n```\nafter", "fn main", "```rust"),
        ] {
            let rows = sticky_context_rows(source, char_at(source, needle));
            assert!(
                rows.iter().any(|row| row.text == expected),
                "missing {expected:?} for {source:?}; got {rows:?}"
            );
        }
    }

    #[test]
    fn sticky_rows_record_the_line_that_pushes_each_context_away() {
        let source = "= Outer\nintro\n== Inner\nbody\n= Next\nafter";
        let rows = sticky_context_rows(source, char_at(source, "body"));

        assert_eq!(
            rows.iter()
                .map(|row| (row.text.as_str(), row.end_line))
                .collect::<Vec<_>>(),
            [("= Outer", 5), ("== Inner", 5)]
        );

        let source = "#let value = (\n  1 + 2\n)\nafter";
        let rows = sticky_context_rows(source, char_at(source, "1 + 2"));
        assert!(rows.iter().all(|row| row.end_line == 4), "{rows:?}");
    }

    #[test]
    fn table_parser_builds_a_rectangular_model_and_preserves_options() {
        let source = "#table(\n  columns: (1fr, 2fr),\n  inset: 4pt,\n  [*Name*], [Value],\n  [Alpha], [42],\n)";
        let table = editable_table_at(source, char_at(source, "Alpha")).unwrap();

        assert_eq!(table.kind, TableKind::Table);
        assert_eq!(table.columns, 2);
        assert_eq!(
            table.cells,
            vec![
                vec!["*Name*".to_owned(), "Value".to_owned()],
                vec!["Alpha".to_owned(), "42".to_owned()],
            ]
        );
        let edit = table.source_edit().unwrap();
        assert_eq!(
            &source[char_range_to_byte(source, edit.range.clone())],
            &source[1..]
        );
        assert!(edit.replacement.contains("columns: (1fr, 2fr),"));
        assert!(edit.replacement.contains("inset: 4pt,"));
        assert!(edit.replacement.contains("[*Name*],"));
    }

    #[test]
    fn table_edit_updates_dimensions_and_round_trips() {
        let source = "#grid(columns: 2, [A], [B], [C], [D])";
        let mut table = editable_table_at(source, char_at(source, "[C]")).unwrap();
        table.columns = 3;
        table.cells = vec![
            vec!["A".into(), "B".into(), "C".into()],
            vec!["D".into(), "E".into(), "F".into()],
        ];

        let replacement = table.render_replacement().unwrap();
        assert!(replacement.starts_with("grid(\n"));
        assert!(replacement.contains("columns: 3,"));
        let reparsed = format!("#{replacement}");
        let round_trip = editable_table_at(&reparsed, char_at(&reparsed, "[E]")).unwrap();
        assert_eq!(round_trip.columns, 3);
        assert_eq!(round_trip.cells, table.cells);
    }

    #[test]
    fn table_resize_operations_keep_the_model_rectangular() {
        let source = "#table(columns: 2, [A], [B], [C], [D])";
        let mut table = editable_table_at(source, char_at(source, "[A]")).unwrap();

        table.add_row();
        assert_eq!(table.row_count(), 3);
        assert_eq!(table.cells[2], vec![String::new(), String::new()]);

        table.add_column();
        assert_eq!(table.columns, 3);
        assert!(table.cells.iter().all(|row| row.len() == 3));
        assert!(table.remove_row(1));
        assert!(!table.remove_row(20));
        assert_eq!(table.row_count(), 2);

        assert!(table.remove_column());
        assert!(table.remove_column());
        assert!(!table.remove_column());
        assert_eq!(table.columns, 1);
        assert!(table.cells.iter().all(|row| row.len() == 1));
        assert!(table.render_replacement().is_ok());
    }

    #[test]
    fn table_parser_supports_default_columns_and_unicode_source_ranges() {
        let source = "é\n  #table([Héllo], [World])";
        let table = editable_table_at(source, char_at(source, "Héllo")).unwrap();
        assert_eq!(table.columns, 1);
        assert_eq!(
            table.cells,
            vec![vec!["Héllo".to_owned()], vec!["World".to_owned()]]
        );

        let edit = table.source_edit().unwrap();
        assert_eq!(
            &source[char_range_to_byte(source, edit.range)],
            "table([Héllo], [World])"
        );
        assert!(edit.replacement.contains("\n    [Héllo],\n"));
        assert!(edit.replacement.ends_with("\n  )"));
    }

    #[test]
    fn reported_notation_table_preserves_rules_and_markup_when_resized() {
        let source = include_str!("../tests/fixtures/table-with-rules.typ");
        let mut table = editable_table_at(source, source.find("table").unwrap()).unwrap();
        assert_eq!(table.row_count(), 12);
        table.add_row();
        let rendered = format!("#{}", table.render_replacement().unwrap());
        assert!(rendered.contains("#strong[Notation]"));
        assert_eq!(rendered.matches("table.hline").count(), 3);
        let round_trip = editable_table_at(&rendered, 2).unwrap();
        assert_eq!(round_trip.cells, table.cells);
        assert_eq!(round_trip.rules.last().unwrap().0, usize::MAX);
        table.remove_row(0);
        assert!(table.render_replacement().is_ok());
    }

    #[test]
    fn table_with_rules_and_inline_markup_round_trips() {
        let source = "#table(columns: (24%, 76%), stroke: none, table.hline(stroke: 0.8pt), [#strong[Notation]], [#strong[Meaning]], table.hline(stroke: 0.5pt), [$m(r)$], [See @def:admissible.], table.hline(stroke: 0.8pt))";
        let table = editable_table_at(source, 2).expect("rules and inline markup are editable");
        assert_eq!(table.row_count(), 2);
        assert_eq!(table.cells[0][0], "#strong[Notation]");
        let rendered = format!("#{}", table.render_replacement().unwrap());
        let round_trip = editable_table_at(&rendered, 2).unwrap();
        assert_eq!(round_trip.cells, table.cells);
        assert_eq!(rendered.matches("table.hline").count(), 3);
    }

    #[test]
    fn table_parser_rejects_dynamic_or_lossy_shapes() {
        let cases = [
            "#table(columns: count, [A])",
            "#table(columns: 2, ..cells)",
            "#table(columns: 2, [A], [B], [incomplete])",
            "#table(columns: 2, [A], table.cell(colspan: 2)[B])",
            "#table(columns: 2, [#let value = 1], [B])",
            "#table(columns: 2, [A], /* keep me */ [B])",
            "#table([A], columns: 1)",
            "#table(columns: (1fr, ..sizes), [A], [B])",
        ];
        for source in cases {
            assert!(
                editable_table_at(source, char_at(source, "table")).is_none(),
                "unexpected editable model for {source:?}"
            );
        }
    }

    #[test]
    fn table_parser_ignores_markup_lookalikes_and_qualified_calls() {
        for source in ["table(columns: 1, [A])", "#custom.table(columns: 1, [A])"] {
            assert!(editable_table_at(source, char_at(source, "table")).is_none());
        }
    }

    #[test]
    fn table_parser_treats_the_markup_hash_as_part_of_the_click_target() {
        let source = "before #table([A]) after";
        let hash = char_at(source, "#table");
        let table = editable_table_at(source, hash).expect("table at leading hash");
        assert_eq!(table.cells, vec![vec!["A".to_owned()]]);
    }

    #[test]
    fn table_edit_refuses_invalid_mutations() {
        let source = "#table(columns: 2, [A], [B])";
        let mut table = editable_table_at(source, char_at(source, "[A]")).unwrap();
        table.cells[0].pop();
        assert!(matches!(
            table.render_replacement(),
            Err(TableEditError::NonRectangular {
                row: 0,
                expected: 2,
                actual: 1
            })
        ));

        table.cells[0].push("#let value = 1".into());
        assert!(matches!(
            table.render_replacement(),
            Err(TableEditError::DynamicCell { row: 0, column: 1 })
        ));

        table.columns = 0;
        assert_eq!(table.render_replacement(), Err(TableEditError::ZeroColumns));
    }

    impl LiteralAssetTarget {
        fn call_range_bytes_for_test(&self, source: &str) -> std::ops::Range<usize> {
            char_range_to_byte(source, self.call_range.clone())
        }

        fn literal_range_bytes_for_test(&self, source: &str) -> std::ops::Range<usize> {
            char_range_to_byte(source, self.literal_range.clone())
        }

        fn value_range_bytes_for_test(&self, source: &str) -> std::ops::Range<usize> {
            char_range_to_byte(source, self.value_range.clone())
        }
    }

    fn char_range_to_byte(source: &str, range: std::ops::Range<usize>) -> std::ops::Range<usize> {
        char_to_byte(source, range.start).unwrap()..char_to_byte(source, range.end).unwrap()
    }
}
