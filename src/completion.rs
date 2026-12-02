//! Local filtering and safe rebasing of completion edits while typing.
use crate::{font_catalog::FontCatalog, tinymist::CompletionItem};
use std::ops::Range;
use tiptoptyp_core::text::lsp_position_at_scalar;
use tiptoptyp_core::text::{LspRange, LspTextEdit, ScalarOffset, SourceIndex};
use typst_syntax::{LinkedNode, Source, SyntaxKind};

/// Case-insensitive subsequence matching. Earlier and consecutive matches rank first.
pub(crate) fn fuzzy_score(candidate: &str, query: &str) -> Option<usize> {
    let candidate = candidate.to_lowercase();
    let mut remaining = candidate.chars().enumerate();
    let mut score = 0;
    let mut previous = None;
    for character in query.to_lowercase().chars() {
        let (index, _) = remaining.find(|(_, value)| *value == character)?;
        score += index
            + if previous.is_some_and(|previous| index == previous + 1) {
                0
            } else {
                8
            };
        previous = Some(index);
    }
    Some(score)
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct FontContext {
    pub(crate) range: Range<usize>,
    pub(crate) query: String,
    quoted: bool,
}

pub(crate) fn font_context(source: &str, cursor: usize) -> Option<FontContext> {
    let byte = byte_at_cursor(source, cursor);
    let prefix = &source[..byte];
    // Complete an unfinished literal before asking the syntax tree to confirm
    // it is the font argument of text(), excluding comments and other calls.
    let colon = prefix.rfind(':')?;
    let value = prefix[colon + 1..].trim_start();
    let quoted = value.starts_with('"');
    if (!quoted && !value.is_empty())
        || value
            .get(1..)
            .is_some_and(|value| value.contains(['"', '\\', '\n']))
    {
        return None;
    }
    let start_byte = byte - value.len() + usize::from(quoted);
    let query = source[start_byte..byte].to_owned();
    let probe = format!(
        "{}\"tiptoptyp-font-probe\")",
        &source[..start_byte - usize::from(quoted)]
    );
    let parsed = Source::detached(probe);
    fn is_font(node: LinkedNode<'_>, byte: usize) -> bool {
        if matches!(node.kind(), SyntaxKind::SetRule | SyntaxKind::FuncCall) {
            let text = node
                .children()
                .find(|child| child.kind() == SyntaxKind::Ident)
                .is_some_and(|name| name.leaf_text() == "text");
            if text
                && let Some(args) = node
                    .children()
                    .find(|child| child.kind() == SyntaxKind::Args)
            {
                for named in args
                    .children()
                    .filter(|child| child.kind() == SyntaxKind::Named)
                {
                    if named
                        .children()
                        .find(|child| child.kind() == SyntaxKind::Ident)
                        .is_some_and(|name| name.leaf_text() == "font")
                        && named.range().contains(&byte)
                    {
                        return true;
                    }
                }
            }
        }
        node.children().any(|child| is_font(child, byte))
    }
    if !is_font(LinkedNode::new(parsed.root()), start_byte) {
        return None;
    }
    let start = source[..start_byte].chars().count();
    let suffix = &source[byte..];
    let end = if quoted {
        cursor
            + suffix
                .chars()
                .take_while(|c| !matches!(c, '"' | '\n' | '\r'))
                .count()
    } else {
        cursor
    };
    // If no closing quote exists, stop at the caret instead of swallowing
    // the rest of an incomplete document.
    let end = if quoted && suffix.chars().take_while(|c| *c != '\n').any(|c| c == '"') {
        end
    } else {
        cursor
    };
    Some(FontContext {
        range: start..end,
        query,
        quoted,
    })
}

pub(crate) fn font_items(
    source: &str,
    cursor: usize,
    catalog: &FontCatalog,
) -> Option<Vec<CompletionItem>> {
    let context = font_context(source, cursor)?;
    let suffix_quote = source.chars().nth(context.range.end) == Some('"');
    Some(
        catalog
            .document_family_names()
            .into_iter()
            .map(|name| {
                let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
                let inserted = format!(
                    "{}{escaped}{}",
                    if context.quoted { "" } else { "\"" },
                    if suffix_quote { "" } else { "\"" }
                );
                CompletionItem {
                    origin: crate::lsp::protocol::CompletionOrigin::Font,
                    label: name.to_owned(),
                    detail: None,
                    documentation: None,
                    filter_text: Some(name.to_owned()),
                    sort_text: None,
                    insert_text: inserted.clone(),
                    insert_text_is_snippet: false,
                    text_edit: Some(LspTextEdit {
                        range: LspRange {
                            start: lsp_position_at_scalar(
                                source,
                                ScalarOffset::new(context.range.start),
                            ),
                            end: lsp_position_at_scalar(
                                source,
                                ScalarOffset::new(context.range.end),
                            ),
                        },
                        new_text: inserted,
                    }),
                    additional_text_edits: Vec::new(),
                }
            })
            .collect(),
    )
}

pub(crate) fn query(source: &str, cursor: usize) -> String {
    if let Some(font) = font_context(source, cursor) {
        return font.query;
    }
    let prefix = &source[..byte_at_cursor(source, cursor)];
    if let Some(start) = reference_start_byte(prefix) {
        return prefix[start + 1..].to_owned();
    }
    prefix
        .rsplit(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-')))
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn byte_at_cursor(source: &str, cursor: usize) -> usize {
    if source.is_ascii() {
        return cursor.min(source.len());
    }
    source
        .char_indices()
        .nth(cursor)
        .map_or(source.len(), |(byte, _)| byte)
}

fn reference_start_byte(prefix: &str) -> Option<usize> {
    let (start, delimiter) = prefix
        .char_indices()
        .rev()
        .find(|(_, c)| !(c.is_alphanumeric() || matches!(c, '_' | '-' | ':' | '.')))?;
    matches!(delimiter, '@' | '<').then_some(start)
}

pub(crate) struct ReferenceContext<'a> {
    index: SourceIndex<'a>,
    from_delimiter: &'a str,
    delimiter: usize,
}

impl<'a> ReferenceContext<'a> {
    pub(crate) fn at(source: &'a str, cursor: usize) -> Option<Self> {
        let start = reference_start_byte(&source[..byte_at_cursor(source, cursor)])?;
        Some(Self {
            index: SourceIndex::new(source),
            from_delimiter: &source[start..],
            delimiter: source[..start].chars().count(),
        })
    }

    fn code(&self, item: &CompletionItem) -> String {
        let (text, edit_start) = item.text_edit.as_ref().map_or(
            (item.insert_text.as_str(), self.delimiter + 1),
            |edit| {
                (
                    edit.new_text.as_str(),
                    self.index.scalar_range(&edit.range).start().get(),
                )
            },
        );
        let mut code: String = self
            .from_delimiter
            .chars()
            .take(edit_start.saturating_sub(self.delimiter))
            .collect();
        code.push_str(text);
        code
    }
}

pub(crate) fn display_label(
    item: &CompletionItem,
    reference: Option<&ReferenceContext<'_>>,
) -> String {
    let code = reference.map(|reference| reference.code(item));
    let primary = code.as_deref().unwrap_or(&item.label);
    let mut parts = vec![primary.to_owned()];
    if code.is_some() && primary != item.label {
        parts.push(item.label.clone());
    }
    if let Some(detail) = &item.detail {
        parts.push(detail.clone());
    }
    parts.join("  —  ")
}

pub(crate) fn filtered_for_source(
    items: &[CompletionItem],
    source: &str,
    cursor: usize,
) -> Vec<CompletionItem> {
    if items.is_empty() {
        return Vec::new();
    }
    let query = query(source, cursor);
    let Some(reference) = ReferenceContext::at(source, cursor) else {
        return filtered(items, &query);
    };
    let candidates = items
        .iter()
        .map(|item| {
            let mut item = item.clone();
            item.filter_text = Some(reference.code(&item));
            item
        })
        .collect::<Vec<_>>();
    filtered(&candidates, &query)
}

pub(crate) fn filtered(items: &[CompletionItem], query: &str) -> Vec<CompletionItem> {
    let mut matches = items
        .iter()
        .filter_map(|item| {
            fuzzy_score(
                item.filter_text
                    .as_deref()
                    .unwrap_or(&item.label)
                    .trim_start_matches(['@', '<'])
                    .trim_matches('"'),
                query,
            )
            .map(|score| (score, item))
        })
        .collect::<Vec<_>>();
    matches.sort_by(|(ls, left), (rs, right)| {
        ls.cmp(rs).then_with(|| {
            left.sort_text
                .as_deref()
                .unwrap_or(&left.label)
                .cmp(right.sort_text.as_deref().unwrap_or(&right.label))
        })
    });
    matches
        .into_iter()
        .take(200)
        .map(|(_, item)| item.clone())
        .collect()
}

/// Only edits to the prefix immediately before the caret may retain results.
/// Main and additional LSP edits are rebased in Unicode scalar coordinates.
pub(crate) fn rebase(
    items: &[CompletionItem],
    old: &str,
    old_cursor: usize,
    new: &str,
    cursor: usize,
) -> Option<Vec<CompletionItem>> {
    let old_chars = old.chars().collect::<Vec<_>>();
    let new_chars = new.chars().collect::<Vec<_>>();
    if old_cursor > old_chars.len()
        || cursor > new_chars.len()
        || old_chars[old_cursor..] != new_chars[cursor..]
    {
        return None;
    }
    let common = old_chars[..old_cursor]
        .iter()
        .zip(&new_chars[..cursor])
        .take_while(|(a, b)| a == b)
        .count();
    let is_reference = reference_start_byte(&old[..byte_at_cursor(old, old_cursor)]).is_some()
        && reference_start_byte(&new[..byte_at_cursor(new, cursor)]).is_some();
    if old_chars[common..old_cursor]
        .iter()
        .chain(&new_chars[common..cursor])
        .any(|c| {
            !(c.is_alphanumeric()
                || matches!(c, '_' | '-')
                || is_reference && matches!(c, ':' | '.'))
        })
    {
        return None;
    }
    let map = |offset: usize| {
        if offset <= common {
            offset
        } else if offset >= old_cursor {
            cursor + offset - old_cursor
        } else {
            cursor
        }
    };
    if items.is_empty() {
        return Some(Vec::new());
    }
    let old_index = SourceIndex::new(old);
    let new_index = SourceIndex::new(new);
    let position = |offset| new_index.position_at_scalar(ScalarOffset::new(offset));
    let mut result = Vec::with_capacity(items.len());
    for item in items {
        if old_index
            .validate_edits(item.additional_text_edits.iter().chain(&item.text_edit))
            .is_err()
        {
            continue;
        }
        let mut item = item.clone();
        if let Some(edit) = &mut item.text_edit {
            let range = old_index.scalar_range(&edit.range).into_range();
            if range.start > common || range.end < old_cursor {
                continue;
            }
            edit.range = LspRange {
                start: position(range.start),
                end: position(cursor + range.end - old_cursor),
            };
        }
        let mut valid = true;
        for edit in &mut item.additional_text_edits {
            let range = old_index.scalar_range(&edit.range).into_range();
            if range.start < old_cursor && range.end > common {
                valid = false;
                break;
            }
            edit.range = LspRange {
                start: position(map(range.start)),
                end: position(map(range.end)),
            };
        }
        if valid {
            result.push(item);
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn member_queries_exclude_the_receiver_but_references_keep_code_punctuation() {
        for (source, expected) in [
            ("#calc.ab", "ab"),
            ("#text(fill: re", "re"),
            ("@sec.intro:one", "sec.intro:one"),
        ] {
            assert_eq!(query(source, source.chars().count()), expected);
        }
        assert!(rebase(&[], "#calc", 5, "#calc.", 6).is_none());
        assert!(rebase(&[], "@sec", 4, "@sec.", 5).is_some());
    }

    fn item(source: &str, range: Range<usize>, insert: &str) -> CompletionItem {
        CompletionItem {
            origin: crate::lsp::protocol::CompletionOrigin::LanguageServer,
            label: "Human-readable title".into(),
            detail: Some("Section 1".into()),
            documentation: None,
            filter_text: None,
            sort_text: None,
            insert_text: insert.into(),
            insert_text_is_snippet: false,
            text_edit: Some(LspTextEdit {
                range: LspRange {
                    start: lsp_position_at_scalar(source, ScalarOffset::new(range.start)),
                    end: lsp_position_at_scalar(source, ScalarOffset::new(range.end)),
                },
                new_text: insert.into(),
            }),
            additional_text_edits: Vec::new(),
        }
    }

    #[test]
    fn reference_rows_start_with_code_and_filter_by_code_instead_of_title() {
        let source = "See @in";
        let item = item(source, 5..7, "intro");
        assert_eq!(
            display_label(&item, ReferenceContext::at(source, 7).as_ref()),
            "@intro  —  Human-readable title  —  Section 1"
        );
        assert_eq!(filtered_for_source(&[item], source, 7).len(), 1);
    }

    #[test]
    fn typing_and_backspace_rebase_unicode_main_and_additional_edits() {
        let old = "🦀 #he\nend";
        let mut item = item(old, 3..5, "heading");
        item.additional_text_edits.push(LspTextEdit {
            range: LspRange {
                start: lsp_position_at_scalar(old, ScalarOffset::new(6)),
                end: lsp_position_at_scalar(old, ScalarOffset::new(9)),
            },
            new_text: "tail".into(),
        });
        let new = "🦀 #hea\nend";
        let rebased = rebase(&[item.clone()], old, 5, new, 6).unwrap();
        assert_eq!(
            tiptoptyp_core::text::apply_text_edits(
                new,
                &[
                    rebased[0].text_edit.clone().unwrap(),
                    rebased[0].additional_text_edits[0].clone()
                ],
                ([0, 0]).map(ScalarOffset::new)
            )
            .unwrap()
            .text,
            "🦀 #heading\ntail"
        );
        let restored = rebase(&rebased, new, 6, old, 5).unwrap();
        assert_eq!(restored, [item]);
        assert!(rebase(&rebased, new, 6, "🦀 #hea elsewhere", 6).is_none());
    }

    #[test]
    fn filtering_happens_before_the_visible_limit() {
        let items = (0..500)
            .map(|i| {
                let mut item = item("#x", 1..2, "x");
                item.label = format!("name{i:03}");
                item
            })
            .collect::<Vec<_>>();
        assert_eq!(filtered(&items, "499")[0].label, "name499");
    }

    #[test]
    fn fuzzy_matching_handles_gaps_case_and_unicode() {
        assert!(fuzzy_score("New Computer Modern", "ncm").is_some());
        assert!(fuzzy_score("Résumé", "RéS").is_some());
        assert!(fuzzy_score("New Computer Modern", "xyz").is_none());
        assert!(fuzzy_score("abcd", "ab") < fuzzy_score("axby", "ab"));
    }
    #[test]
    fn fonts_are_offered_after_colon_space_and_open_quote_only_in_text_calls() {
        for source in [
            "#set text(font:",
            "#set text(font: ",
            "#set text(font: \"",
            "#text(font: \"New Co",
        ] {
            assert!(
                font_context(source, source.chars().count()).is_some(),
                "{source}"
            );
        }
        for source in [
            "// #set text(font: \"",
            "#other(font: \"",
            "#set text(size: \"",
            "#set text(font: family",
        ] {
            assert!(
                font_context(source, source.chars().count()).is_none(),
                "{source}"
            );
        }
    }
    #[test]
    fn font_edits_preserve_closing_quotes_and_filter_before_limiting() {
        let source = "#set text(font: \"New Co\")";
        let cursor = source.find("Co").unwrap() + 2;
        let items = font_items(source, cursor, &FontCatalog::snapshot_fixture()).unwrap();
        assert!(items.iter().all(|item| item.detail.is_none()));
        let selected = filtered(&items, "ncm");
        assert_eq!(selected.len(), 1);
        assert_eq!(
            selected[0].text_edit.as_ref().unwrap().new_text,
            "New Computer Modern"
        );
    }
}
