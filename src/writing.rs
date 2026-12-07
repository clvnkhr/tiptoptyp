//! Offline writing checks. Locations are Unicode scalar offsets, like Harper.
mod cache;
#[cfg(test)]
mod perf;
pub(crate) mod prose_rules;
mod rules;
mod spelling;
pub(crate) use cache::Checker;
use rules::DEFAULT_RULE_OVERRIDES;
pub(crate) use rules::RuleOverrides;

#[derive(Clone, Copy, Default)]
pub(crate) struct Options<'a> {
    pub(crate) dictionary: &'a str,
    pub(crate) tex_prose_rules: Option<&'a prose_rules::TexProseRules>,
    pub(crate) ignore_capitalized_names: bool,
    pub(crate) rule_overrides: Option<&'a RuleOverrides>,
}

/// Validate the editable dictionary before publishing it to background checks.
pub(crate) fn validate_dictionary(text: &str) -> Result<(), String> {
    if text.len() > 64 * 1024 {
        return Err("The personal dictionary must be 64 KiB or smaller.".into());
    }
    for (index, line) in text.lines().enumerate() {
        let word = line.trim();
        if word.is_empty() {
            continue;
        }
        if word.chars().count() > 128 {
            return Err(format!(
                "Personal dictionary line {} exceeds 128 characters.",
                index + 1
            ));
        }
        if word.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
            return Err(format!(
                "Personal dictionary line {} must contain one word, without spaces or control characters.",
                index + 1
            ));
        }
    }
    Ok(())
}

/// Sort words by their case-insensitive base letters while preserving spelling,
/// accents, capitalization and the original presence of a final newline.
pub(crate) fn alphabetize_dictionary(text: &mut String) {
    use unicode_normalization::{UnicodeNormalization as _, char::is_combining_mark};

    let mut words: Vec<_> = text
        .lines()
        .filter(|word| !word.trim().is_empty())
        .map(|word| {
            let sort_key: String = word
                .trim()
                .nfd()
                .filter(|ch| !is_combining_mark(*ch))
                .flat_map(char::to_lowercase)
                .collect();
            (sort_key, word)
        })
        .collect();
    if words.is_sorted() {
        return;
    }
    words.sort_unstable();
    let mut ordered = String::with_capacity(text.len());
    for (_, word) in words {
        if !ordered.is_empty() {
            ordered.push('\n');
        }
        ordered.push_str(word);
    }
    if text.ends_with('\n') {
        ordered.push('\n');
    }
    *text = ordered;
}

/// Manual grammar admission uses Harper's source parser, with an optional
/// formatting mask. Automatic Harper checks retain their existing behavior.
pub(crate) fn liquid_prose_tokens(
    source: &[char],
    kind: DocumentKind,
    skip_formatted: bool,
    tex_rules: Option<&prose_rules::TexProseRules>,
) -> Vec<harper_core::Token> {
    use harper_core::parsers::Parser;
    if kind == DocumentKind::Tex
        && let Some(rules) = tex_rules
    {
        let mut tokens = tex_prose::TexProse::parse_with_rules(source, rules, skip_formatted);
        normalize_tokens(source, &mut tokens);
        return tokens;
    }
    if !skip_formatted {
        return Prose(kind).parse(source);
    }
    let mut tokens = match kind {
        DocumentKind::Tex => tex_prose::TexProse::parse_skipping_formatting(source),
        DocumentKind::Typst => typst_prose::TypstProse::parse_skipping_formatting(source),
        _ => Vec::new(),
    };
    normalize_tokens(source, &mut tokens);
    tokens
}

/// LTeX receives rendered prose/content blocks, never Typst code string values.
pub(crate) fn ltex_prose_tokens(source: &[char]) -> Vec<harper_core::Token> {
    let mut tokens = typst_prose::TypstProse::parse_for_ltex(source);
    normalize_tokens(source, &mut tokens);
    tokens
}

/// Sentence boundaries require only lexical analysis. Keep the spelling
/// dictionary lazy when LTeX+ is enabled without Harper.
pub(crate) fn latex_sentence_tokens(source: &[char]) -> Vec<harper_core::Token> {
    use harper_core::parsers::Parser;

    let mut tokens = tex_prose::TexProse.parse(source);
    normalize_paragraph_breaks(source, &mut tokens);
    spelling::merge_apostrophes(source, &mut tokens);
    tokens
}

mod tex_prose;
mod typst_prose;
use crate::{
    diagnostics::{
        Diagnostic, DiagnosticCorrection, DiagnosticLocation, DiagnosticSeverity, DiagnosticSource,
    },
    document::DocumentKind,
};
#[cfg(test)]
use harper_core::linting::Linter;
use harper_core::{
    Dialect, Document,
    linting::LintGroup,
    spell::{FstDictionary, MergedDictionary},
};
use std::{
    path::Path,
    sync::{Arc, LazyLock},
};

/// Keep Harper's rule identity alongside each lint, including in paragraph
/// cache hits. A category alone cannot identify a rule or its configuration.
#[derive(Debug, Clone, PartialEq)]
struct NamedLint {
    rule: String,
    lint: harper_core::linting::Lint,
    // Derived from Harper's final sentence tokens, before raw lints enter the
    // paragraph cache. Relative span remapping does not change this property.
    sentence_initial: bool,
}
impl std::ops::Deref for NamedLint {
    type Target = harper_core::linting::Lint;
    fn deref(&self) -> &Self::Target {
        &self.lint
    }
}
impl std::ops::DerefMut for NamedLint {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.lint
    }
}
fn configured_linter(
    dictionary: Arc<MergedDictionary>,
    dialect: Dialect,
    overrides: &RuleOverrides,
) -> LintGroup {
    let mut linter = LintGroup::new_curated(dictionary, dialect);
    overrides.apply(&mut linter);
    linter
}

fn named_lints(linter: &mut LintGroup, document: &Document) -> Vec<NamedLint> {
    let first_words = spelling::sentence_initial_words(document.get_tokens());
    linter
        .organized_lints(document)
        .into_iter()
        .flat_map(|(rule, lints)| {
            let first_words = &first_words;
            lints.into_iter().map(move |lint| NamedLint {
                sentence_initial: lint.lint_kind == harper_core::linting::LintKind::Spelling
                    && first_words
                        .binary_search(&(lint.span.start, lint.span.end))
                        .is_ok(),
                rule: rule.clone(),
                lint,
            })
        })
        .collect()
}

const MATH_WORDS: &str = include_str!("../assets/dictionaries/mathematics.txt");

// Construct once on the writing worker, and reuse for parsing and linting. Keep
// Harper's richer metadata for existing words; the supplement adds spellings
// without guessing their grammatical roles or accepting arbitrary affixes.
static WRITING_DICTIONARY: LazyLock<Arc<MergedDictionary>> = LazyLock::new(|| {
    use harper_core::spell::Dictionary;
    let curated = FstDictionary::curated();
    let words = MATH_WORDS
        .lines()
        .flat_map(spelling::dictionary_variants)
        .filter(|word| !curated.contains_word_str(word))
        .map(|word| {
            (
                word.chars().collect(),
                harper_core::DictWordMetadata::default(),
            )
        })
        .collect();
    let mut dictionary = MergedDictionary::new();
    dictionary.add_dictionary(curated);
    dictionary.add_dictionary(Arc::new(FstDictionary::new(words)));
    Arc::new(dictionary)
});

#[cfg(test)]
pub(crate) fn check(
    source: &str,
    kind: DocumentKind,
    path: &Path,
    grammar: bool,
    unicode: bool,
    language: crate::settings::WritingLanguage,
) -> Vec<Diagnostic> {
    check_uncached(source, kind, path, grammar, unicode, language)
}

/// Full-document reference path for equivalence tests and matched measurements.
#[cfg(test)]
fn check_uncached(
    source: &str,
    kind: DocumentKind,
    path: &Path,
    grammar: bool,
    unicode: bool,
    language: crate::settings::WritingLanguage,
) -> Vec<Diagnostic> {
    use harper_core::parsers::Parser;
    let characters: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut lints = Vec::new();
    if grammar
        && matches!(kind, DocumentKind::Typst | DocumentKind::Tex)
        && let Some(dialect) = writing_dialect(source, kind, language)
    {
        tokens = Prose(kind).parse(&characters);
        let document = Document::new_from_chars(
            characters.clone().into(),
            &cache::Replay(&tokens),
            WRITING_DICTIONARY.as_ref(),
        );
        let mut linter = configured_linter(
            Arc::clone(&WRITING_DICTIONARY),
            dialect,
            &DEFAULT_RULE_OVERRIDES,
        );
        lints = named_lints(&mut linter, &document);
    }
    diagnostics(&characters, &tokens, lints, path, unicode, false)
}

fn diagnostics(
    characters: &[char],
    tokens: &[harper_core::Token],
    lints: Vec<NamedLint>,
    path: &Path,
    unicode: bool,
    ignore_capitalized_names: bool,
) -> Vec<Diagnostic> {
    let indentation = indentation_ranges(characters);
    // Name evidence belongs to the current whole document, not to a cached block.
    let names = spelling::Names::new(characters, tokens);
    let mut issues: Vec<(usize, String, &'static str, Option<DiagnosticCorrection>)> = lints
        .into_iter()
        .filter(|lint| {
            let next = indentation.partition_point(|range| range.end <= lint.span.start);
            !indentation
                .get(next)
                .is_some_and(|range| range.start <= lint.span.start && lint.span.end <= range.end)
        })
        .filter(|lint| {
            lint.lint_kind != harper_core::linting::LintKind::Spelling
                || !(names.contains(lint.span.start, lint.span.end)
                    || (ignore_capitalized_names
                        && !lint.sentence_initial
                        && spelling::capitalized_name_span(
                            characters,
                            lint.span.start,
                            lint.span.end,
                        )))
        })
        .filter(|lint| lint.span.start <= lint.span.end && lint.span.end <= characters.len())
        .map(|lint| {
            let range = lint.span.start..lint.span.end;
            let original: String = characters[range.clone()].iter().collect();
            let safe = correction_range_is_prose(characters, tokens, &range);
            let replacements = if safe {
                lint.suggestions
                    .iter()
                    .map(|suggestion| {
                        use harper_core::linting::Suggestion;
                        match suggestion {
                            Suggestion::ReplaceWith(chars) => chars.iter().collect(),
                            Suggestion::InsertAfter(chars) => {
                                original.chars().chain(chars.iter().copied()).collect()
                            }
                            Suggestion::Remove => String::new(),
                        }
                    })
                    .filter(|replacement| replacement != &original)
                    .collect()
            } else {
                Vec::new()
            };
            let correction = DiagnosticCorrection::new(
                range.clone(),
                original,
                Some(lint.rule),
                Some(lint.lint.lint_kind.to_string_key()),
                replacements,
            );
            (range.start, lint.lint.message, "Harper", Some(correction))
        })
        .collect();
    if unicode {
        for (index, &ch) in characters.iter().enumerate() {
            let description = match ch {
                '\u{200b}' => Some("zero-width space"),
                '\u{200c}' => Some("zero-width non-joiner"),
                '\u{200d}' => Some("zero-width joiner"),
                '\u{2060}' => Some("word joiner"),
                '\u{feff}' => Some("embedded byte-order mark"),
                '\u{00ad}' => Some("soft hyphen"),
                '\u{00a0}' => Some("non-breaking space"),
                '\u{202f}' => Some("narrow non-breaking space"),
                '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {
                    Some("bidirectional control")
                }
                '\u{3000}' => Some("ideographic space"),
                '\u{ff01}'..='\u{ff5e}' => Some("full-width ASCII lookalike"),
                _ => None,
            };
            if let Some(description) = description {
                issues.push((
                    index,
                    format!("U+{:04X}: {description}", ch as u32),
                    "Unicode",
                    None,
                ));
            }
        }
        let mut start = 0;
        for word in characters.split_inclusive(|c| !c.is_alphanumeric() && *c != '_') {
            if word.iter().any(char::is_ascii_alphabetic) {
                for (offset, &ch) in word.iter().enumerate() {
                    if "аесорхуАВСЕНКМОРТХіјѕΙΟΡΧορχ".contains(ch) {
                        issues.push((
                            start + offset,
                            format!(
                                "U+{:04X}: a Latin lookalike in a mixed-script word",
                                ch as u32
                            ),
                            "Unicode",
                            None,
                        ));
                    }
                }
            }
            start += word.len();
        }
    }
    issues.sort_by_key(|issue| issue.0);
    // Walk only as far as the last issue; no per-character location allocation.
    let (mut scalar, mut line, mut column) = (0, 1, 1);
    issues
        .into_iter()
        .take(1000)
        .map(|(offset, message, provider, correction)| {
            while scalar < offset.min(characters.len()) {
                if characters[scalar] == '\n' {
                    line += 1;
                    column = 1;
                } else {
                    column += 1;
                }
                scalar += 1;
            }
            Diagnostic {
                provider: Some(provider.into()),
                severity: DiagnosticSeverity::Help,
                source: DiagnosticSource::File(path.to_owned()),
                location: Some(DiagnosticLocation { line, column }),
                message,
                details: correction
                    .as_ref()
                    .and_then(|correction| correction.rule.as_ref())
                    .map(|rule| vec![format!("Code: {rule}")])
                    .unwrap_or_default(),
                correction,
            }
        })
        .collect()
}
/// A whole-span replacement must not erase formatting, a command, or math
/// that the prose parser deliberately omitted from the spelling input.
fn correction_range_is_prose(
    characters: &[char],
    tokens: &[harper_core::Token],
    range: &std::ops::Range<usize>,
) -> bool {
    let mut cursor = range.start;
    let first = tokens.partition_point(|token| token.span.end <= cursor);
    for token in &tokens[first..] {
        if token.span.start >= range.end {
            break;
        }
        if token.kind.is_unlintable() {
            return false;
        }
        let gap_end = token.span.start.min(range.end);
        if cursor < gap_end
            && !characters[cursor..gap_end]
                .iter()
                .all(|ch| ch.is_whitespace())
        {
            return false;
        }
        cursor = cursor.max(token.span.end.min(range.end));
    }
    cursor >= range.end
        || characters[cursor..range.end]
            .iter()
            .all(|ch| ch.is_whitespace())
}

/// Preserve Harper's original scalar coordinates; indentation is source layout,
/// not prose. Inline whitespace and all non-whitespace lints remain eligible.
fn indentation_ranges(characters: &[char]) -> Vec<std::ops::Range<usize>> {
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    let mut line_start = true;
    for (index, &ch) in characters.iter().enumerate() {
        if line_start && matches!(ch, ' ' | '\t') {
            if let Some(last) = ranges.last_mut().filter(|last| last.end == index) {
                last.end += 1;
            } else {
                ranges.push(index..index + 1);
            }
        } else {
            line_start = matches!(ch, '\r' | '\n');
        }
    }
    ranges
}

/// Reads syntax rather than matching comments, examples, nested functions or strings.
#[cfg(test)]
fn writing_dialect(
    source: &str,
    kind: DocumentKind,
    language: crate::settings::WritingLanguage,
) -> Option<Dialect> {
    use crate::settings::WritingLanguage;
    if kind == DocumentKind::Tex
        && let Ok(directives) = crate::tex::magic::parse(source)
        && let Some(spellcheck) = directives.spellcheck
    {
        return match spellcheck {
            crate::tex::magic::Spellcheck::Disabled => None,
            crate::tex::magic::Spellcheck::Language(language) => resolve_dialect(
                WritingLanguage::Auto,
                Some(&language.to_ascii_lowercase().replace('_', "-")),
                None,
            ),
        };
    }
    match language {
        WritingLanguage::British => return Some(Dialect::British),
        WritingLanguage::American => return Some(Dialect::American),
        WritingLanguage::Auto => {}
    }
    let (lang, region) = document_language(source, kind);
    resolve_dialect(language, lang.as_deref(), region.as_deref())
}

#[cfg(test)]
#[test]
fn tex_magic_spellcheck_overrides_default_dialect_and_can_disable_writing_checks() {
    use crate::settings::WritingLanguage;
    assert!(matches!(
        writing_dialect(
            "% !TeX spellcheck = en_US\nText",
            DocumentKind::Tex,
            WritingLanguage::British
        ),
        Some(Dialect::American)
    ));
    assert!(matches!(
        writing_dialect(
            "% !TeX spellcheck = en-GB\nText",
            DocumentKind::Tex,
            WritingLanguage::American
        ),
        Some(Dialect::British)
    ));
    assert!(
        writing_dialect(
            "% !TeX spellcheck = none\nText",
            DocumentKind::Tex,
            WritingLanguage::British
        )
        .is_none()
    );
    assert!(
        writing_dialect(
            "% !TeX spellcheck = de-DE\nText",
            DocumentKind::Tex,
            WritingLanguage::Auto
        )
        .is_none()
    );
    assert_eq!(
        document_language("% !TeX spellcheck = fr_FR\nTexte", DocumentKind::Tex),
        (Some("fr-fr".into()), None)
    );
    assert!(matches!(
        writing_dialect(
            "// !TeX spellcheck = none\nText",
            DocumentKind::Typst,
            WritingLanguage::British
        ),
        Some(Dialect::British)
    ));
}

/// Literal document language declarations; no dictionary or lint work.
pub(crate) fn document_language(
    source: &str,
    kind: DocumentKind,
) -> (Option<String>, Option<String>) {
    use typst_syntax::ast::{Arg, Expr, SetRule};
    let mut lang = None;
    let mut region = None;
    if kind == DocumentKind::Tex {
        if let Ok(directives) = crate::tex::magic::parse(source)
            && let Some(crate::tex::magic::Spellcheck::Language(language)) = directives.spellcheck
        {
            lang = Some(language.to_ascii_lowercase().replace('_', "-"));
        }
        return (lang, region);
    }
    if kind == DocumentKind::Typst {
        let syntax = typst_syntax::parse(source);
        for node in syntax.children() {
            let Some(rule) = node.cast::<SetRule>() else {
                continue;
            };
            if !matches!(rule.target(), Expr::Ident(name) if name.as_str() == "text")
                || rule.condition().is_some()
            {
                continue;
            }
            for arg in rule.args().items() {
                if let Arg::Named(named) = arg
                    && let Expr::Str(value) = named.expr()
                {
                    match named.name().as_str() {
                        "lang" => lang = Some(value.get().to_ascii_lowercase().to_string()),
                        "region" => region = Some(value.get().to_ascii_lowercase().to_string()),
                        _ => {}
                    }
                }
            }
        }
    }
    (lang, region)
}

fn resolve_dialect(
    language: crate::settings::WritingLanguage,
    lang: Option<&str>,
    region: Option<&str>,
) -> Option<Dialect> {
    match language {
        crate::settings::WritingLanguage::British => return Some(Dialect::British),
        crate::settings::WritingLanguage::American => return Some(Dialect::American),
        crate::settings::WritingLanguage::Auto => {}
    }
    match lang {
        Some("en-us") => Some(Dialect::American),
        Some("en-gb" | "en-uk") => Some(Dialect::British),
        Some("en") | None => Some(if region == Some("us") {
            Dialect::American
        } else {
            Dialect::British
        }),
        _ => None,
    }
}

/// A blank line may contain indentation. Harper only joins adjacent newline
/// tokens, so newline/space/newline otherwise stays inside one sentence. Join
/// admitted original whitespace only: omitted inline syntax and opaque math
/// must never manufacture a paragraph break.
fn normalize_paragraph_breaks(source: &[char], tokens: &mut Vec<harper_core::Token>) {
    use harper_core::{Span, Token, TokenKind};
    let layout = |token: &Token| {
        // PlainEnglish lexes the CR half of CRLF as one Unlintable scalar.
        // Admit only this exact newline prefix, never an opaque syntax range.
        let carriage = token.kind.is_unlintable()
            && token.span.len() == 1
            && source.get(token.span.start) == Some(&'\r')
            && source.get(token.span.end) == Some(&'\n');
        (matches!(token.kind, TokenKind::Space(_) | TokenKind::Newline(_)) || carriage)
            && source
                .get(token.span.start..token.span.end)
                .is_some_and(|content| content.iter().all(|ch| ch.is_whitespace()))
    };
    let mut read = 0;
    let mut write = 0;
    while read < tokens.len() {
        if !layout(&tokens[read]) {
            if write != read {
                tokens[write] = tokens[read].clone();
            }
            write += 1;
            read += 1;
            continue;
        }
        let start = tokens[read].span.start;
        let mut end = tokens[read].span.end;
        let mut next = read + 1;
        while next < tokens.len()
            && tokens[next].span.start >= end
            && layout(&tokens[next])
            && source
                .get(end..tokens[next].span.start)
                .is_some_and(|gap| gap.iter().all(|ch| ch.is_whitespace()))
        {
            end = tokens[next].span.end;
            next += 1;
        }
        let blank_line = source[start..end]
            .iter()
            .filter(|&&ch| ch == '\n')
            .take(2)
            .count()
            == 2;
        if blank_line {
            tokens[write] = Token::new(Span::new(start, end), TokenKind::ParagraphBreak);
            write += 1;
        } else {
            for index in read..next {
                if write != index {
                    tokens[write] = tokens[index].clone();
                }
                write += 1;
            }
        }
        read = next;
    }
    tokens.truncate(write);
}

fn normalize_tokens(source: &[char], tokens: &mut Vec<harper_core::Token>) {
    normalize_paragraph_breaks(source, tokens);
    spelling::merge_apostrophes(source, tokens);
    spelling::merge_reviewed_compounds(source, tokens);
}

/// One parser boundary keeps language-specific prose admission and compound
/// recognition consistent. Tokens retain the original Unicode-scalar spans.
struct Prose(DocumentKind);
impl harper_core::parsers::Parser for Prose {
    fn parse(&self, source: &[char]) -> Vec<harper_core::Token> {
        let mut tokens = match self.0 {
            DocumentKind::Tex => tex_prose::TexProse.parse(source),
            DocumentKind::Typst => typst_prose::TypstProse.parse(source),
            _ => Vec::new(),
        };
        normalize_tokens(source, &mut tokens);
        tokens
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admitted_blank_layout_lines_split_paragraphs_but_omitted_syntax_and_math_do_not() {
        use harper_core::{TokenKind, parsers::Parser};
        for kind in [DocumentKind::Typst, DocumentKind::Tex] {
            for source in [
                "A correct result\n  \nMisspelld follows.",
                "A correct result\r\n \t\r\nMisspelld follows.",
            ] {
                let chars: Vec<_> = source.chars().collect();
                let tokens = Prose(kind).parse(&chars);
                let boundary = tokens
                    .iter()
                    .find(|token| token.kind == TokenKind::ParagraphBreak)
                    .unwrap_or_else(|| panic!("real blank line: {kind:?}: {source:?}: {tokens:?}"));
                let content = boundary.span.get_content(&chars);
                assert!(content.iter().all(|ch| ch.is_whitespace()));
                assert_eq!(content.iter().filter(|&&ch| ch == '\n').count(), 2);
            }
        }
        for (kind, source) in [
            (
                DocumentKind::Typst,
                "A sentence continues\n#emph[\nwith prose] afterward.",
            ),
            (
                DocumentKind::Tex,
                "A sentence continues\n\\emph{\nwith prose} afterward.",
            ),
            (
                DocumentKind::Typst,
                "We obtain\n$ x = 1,\n  \n y = 2 $\nwhere the bound holds.",
            ),
            (
                DocumentKind::Tex,
                "We obtain\n\\[x=1,\n  \n y=2\\]\nwhere the bound holds.",
            ),
        ] {
            let chars: Vec<_> = source.chars().collect();
            let tokens = Prose(kind).parse(&chars);
            assert!(
                tokens
                    .iter()
                    .all(|token| token.kind != TokenKind::ParagraphBreak),
                "layout/opaque math must stay in one prose paragraph: {kind:?}: {source:?}: {tokens:?}"
            );
        }
    }

    #[test]
    fn harper_retains_rule_ranges_categories_and_replacements_on_cache_hits() {
        for kind in [DocumentKind::Tex, DocumentKind::Typst] {
            let source = "é 😀 This is teh result.";
            let mut checker = Checker::default();
            let first = checker.check(
                source,
                kind,
                Path::new("test"),
                true,
                false,
                crate::settings::WritingLanguage::British,
            );
            let second = checker.check(
                source,
                kind,
                Path::new("test"),
                true,
                false,
                crate::settings::WritingLanguage::British,
            );
            assert_eq!(first, second);
            let correction = first
                .iter()
                .filter_map(|diagnostic| diagnostic.correction.as_ref())
                .find(|correction| correction.original == "teh")
                .expect("a real spelling correction");
            let start = source[..source.find("teh").unwrap()].chars().count();
            assert_eq!(correction.range, start..start + 3);
            assert_eq!(correction.rule.as_deref(), Some("SpellCheck"));
            assert_eq!(correction.category.as_deref(), Some("Spelling"));
            assert!(
                correction
                    .replacements
                    .iter()
                    .any(|replacement| replacement == "the")
            );
        }
    }

    #[test]
    fn grammar_replacements_cannot_erase_masked_markup_or_math() {
        use harper_core::{
            Span, Token, TokenKind,
            linting::{Lint, LintKind, Suggestion},
        };
        for source in ["the *the*", "the $x$ the", r"the \emph{the}"] {
            let characters: Vec<_> = source.chars().collect();
            let tokens = vec![
                Token::new(Span::new(0, 3), TokenKind::Word(None)),
                Token::new(Span::new(3, characters.len()), TokenKind::Unlintable),
            ];
            let lints = vec![NamedLint {
                rule: "RepeatedWords".into(),
                sentence_initial: false,
                lint: Lint {
                    span: Span::new(0, characters.len()),
                    lint_kind: LintKind::Repetition,
                    suggestions: vec![Suggestion::ReplaceWith("the".chars().collect())],
                    message: "Repeated word".into(),
                    priority: 1,
                },
            }];
            let diagnostic =
                diagnostics(&characters, &tokens, lints, Path::new("test"), false, false)
                    .pop()
                    .unwrap();
            let correction = diagnostic.correction.unwrap();
            assert_eq!(correction.original, source);
            assert!(correction.replacements.is_empty(), "{source}");
        }
    }

    #[test]
    fn insertion_and_removal_suggestions_become_exact_full_span_replacements() {
        use harper_core::{
            Span, Token, TokenKind,
            linting::{Lint, Suggestion},
        };
        let characters: Vec<_> = "word".chars().collect();
        let tokens = vec![Token::new(Span::new(0, 4), TokenKind::Word(None))];
        let lints = vec![NamedLint {
            rule: "Test".into(),
            sentence_initial: false,
            lint: Lint {
                span: Span::new(0, 4),
                suggestions: vec![Suggestion::InsertAfter(vec![',']), Suggestion::Remove],
                message: "Test correction".into(),
                ..Lint::default()
            },
        }];
        let diagnostic = diagnostics(&characters, &tokens, lints, Path::new("test"), false, false)
            .pop()
            .unwrap();
        assert_eq!(diagnostic.correction.unwrap().replacements, ["word,", ""]);
    }

    #[test]
    fn personal_dictionary_validation_is_bounded_and_reports_the_bad_line() {
        assert!(validate_dictionary("\n Leray \nMacDonald\nwell-posedness\nTao’s\n").is_ok());
        assert!(validate_dictionary(&"é".repeat(128)).is_ok());
        assert!(
            validate_dictionary(&"é".repeat(129))
                .unwrap_err()
                .contains("line 1")
        );
        assert!(
            validate_dictionary("one\ntwo words")
                .unwrap_err()
                .contains("line 2")
        );
        assert!(
            validate_dictionary("one\ncontrol\u{0}word")
                .unwrap_err()
                .contains("line 2")
        );
        assert!(
            validate_dictionary(&"a\n".repeat(32 * 1024 + 1))
                .unwrap_err()
                .contains("64 KiB")
        );
    }

    #[test]
    fn native_harper_math_fixtures_only_report_intentionally_added_errors() {
        for (kind, source) in [
            (
                DocumentKind::Typst,
                include_str!("../manual-tests/harper-math-prose.typ"),
            ),
            (
                DocumentKind::Tex,
                include_str!("../manual-tests/harper-math-prose.tex"),
            ),
        ] {
            let path = Path::new("fixture");
            let issues = check(
                source,
                kind,
                path,
                true,
                false,
                crate::settings::WritingLanguage::Auto,
            );
            assert!(issues.is_empty(), "{kind:?}: {issues:?}");
            let (prefix, suffix) = if kind == DocumentKind::Tex {
                (
                    source.strip_suffix("\\end{document}\n").unwrap(),
                    "\\end{document}\n",
                )
            } else {
                (source, "")
            };
            let edited = format!(
                "{prefix}This sentence contains a misspelld word.\nThis is the the simple result.\n{suffix}"
            );
            let issues = check(
                &edited,
                kind,
                path,
                true,
                false,
                crate::settings::WritingLanguage::Auto,
            );
            let first_line = prefix.matches('\n').count() + 1;
            let locations: Vec<_> = issues
                .iter()
                .map(|issue| {
                    let location = issue.location.unwrap();
                    (location.line, location.column)
                })
                .collect();
            assert_eq!(
                locations,
                [(first_line, 26), (first_line + 1, 9)],
                "{kind:?}: {issues:?}"
            );
            assert!(
                issues
                    .iter()
                    .all(|issue| issue.source == DiagnosticSource::File(path.to_owned()))
            );
        }
    }

    #[test]
    fn math_sentence_punctuation_does_not_exempt_sentence_initial_typos_as_names() {
        for (kind, source) in [
            (
                DocumentKind::Typst,
                "We obtain $ x = 1. $ Misspelld follows.",
            ),
            (DocumentKind::Tex, r"We obtain \[x=1.\] Misspelld follows."),
        ] {
            let issues = check(
                source,
                kind,
                Path::new("fixture"),
                true,
                false,
                crate::settings::WritingLanguage::British,
            );
            let column = source.find("Misspelld").unwrap() + 1;
            assert!(
                issues
                    .iter()
                    .any(|issue| issue.location == Some(DiagnosticLocation { line: 1, column })),
                "sentence-initial typo must remain visible: {kind:?}: {issues:?}"
            );
        }
    }

    #[test]
    fn display_punctuation_keeps_continuations_and_real_capitalization_errors_distinct() {
        for (kind, equation) in [
            (DocumentKind::Typst, "$ x = 1PUNCT $"),
            (DocumentKind::Tex, r"\[x=1PUNCT\]"),
            (DocumentKind::Tex, r"\begin{align}x&=1PUNCT\end{align}"),
        ] {
            for punctuation in [",", "."] {
                let source = format!(
                    "We obtain\n{}\nthere are several solutions to this equation.",
                    equation.replace("PUNCT", punctuation)
                );
                let issues = check(
                    &source,
                    kind,
                    Path::new("fixture"),
                    true,
                    false,
                    crate::settings::WritingLanguage::British,
                );
                if punctuation == "," {
                    assert!(
                        issues.is_empty(),
                        "valid continuation: {kind:?}: {issues:?}"
                    );
                } else {
                    assert!(
                        issues.iter().any(|issue| issue.location
                            == Some(DiagnosticLocation { line: 3, column: 1 })
                            && issue.message.contains("capital")),
                        "real sentence start needs capitalization: {kind:?}: {issues:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn indented_tex_formatting_inside_a_math_continuation_is_not_a_new_sentence() {
        let source = "The estimate holds\n\\[x=1,\\]\nwhere\n    \\emph{the theorem gives several solutions to this equation.}";
        let issues = check(
            source,
            DocumentKind::Tex,
            Path::new("fixture"),
            true,
            false,
            crate::settings::WritingLanguage::British,
        );
        assert!(
            issues.is_empty(),
            "correct indented continuation: {issues:?}"
        );
    }

    #[test]
    fn mathematical_dot_runs_do_not_make_continuations_capitalization_errors() {
        for (kind, equation) in [
            (DocumentKind::Typst, "$ xDOTS $"),
            (DocumentKind::Tex, r"\[xDOTS\]"),
        ] {
            for dots in ["..", "...", "...."] {
                let source = format!(
                    "The sequence\n{}\ncontinues with several terms.",
                    equation.replace("DOTS", dots)
                );
                let issues = check(
                    &source,
                    kind,
                    Path::new("fixture"),
                    true,
                    false,
                    crate::settings::WritingLanguage::British,
                );
                assert!(
                    issues.is_empty(),
                    "mathematical ellipsis: {kind:?}: {issues:?}"
                );
            }
        }
    }

    #[test]
    fn mathematical_prose_is_accepted_in_typst_and_tex_without_hiding_errors() {
        for kind in [DocumentKind::Typst, DocumentKind::Tex] {
            let source = "These semigroups are nonautonomous.\nThe eigenfunctions are quasilinear.\nThis is the the misspelld conclusion.";
            let issues = check(
                source,
                kind,
                Path::new("fixture"),
                true,
                false,
                crate::settings::WritingLanguage::British,
            );
            assert!(
                issues.iter().all(|issue| issue.location.unwrap().line == 3),
                "{kind:?}: {issues:?}"
            );
            assert!(
                issues
                    .iter()
                    .any(|issue| issue.location.unwrap().column == 9),
                "repeated words must still be checked: {issues:?}"
            );
            assert!(
                issues
                    .iter()
                    .any(|issue| issue.location.unwrap().column == 17),
                "ordinary misspellings must still be checked: {issues:?}"
            );
        }
    }

    #[test]
    fn mathematical_typos_and_repeated_terms_are_reported_in_both_adapters() {
        for kind in [DocumentKind::Typst, DocumentKind::Tex] {
            let issues = check(
                "This semigrop is nonautonomus.\nThis operator is quasiliner.\nThis is a semigroup semigroup.",
                kind,
                Path::new("fixture"),
                true,
                false,
                crate::settings::WritingLanguage::American,
            );
            for (line, column) in [(1, 6), (1, 18), (2, 18)] {
                assert!(
                    issues
                        .iter()
                        .any(|issue| issue.location == Some(DiagnosticLocation { line, column })),
                    "{kind:?}: typo at {line}:{column} must be reported: {issues:?}"
                );
            }
            assert!(
                issues.iter().any(|issue| issue.location.unwrap().line == 3),
                "repeated mathematical words must be reported: {issues:?}"
            );
        }
    }

    #[test]
    fn math_dictionary_is_reviewed_and_reused_and_suggests_math_spellings() {
        use harper_core::spell::Dictionary;
        let words: Vec<_> = MATH_WORDS.lines().collect();
        assert!(words.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(
            words.iter().all(|word| word.len() >= 4
                && word.split('-').all(|part| !part.is_empty()
                    && part.bytes().all(|letter| letter.is_ascii_lowercase())))
        );
        let dictionary = Arc::clone(&WRITING_DICTIONARY);
        assert!(Arc::ptr_eq(&dictionary, &WRITING_DICTIONARY));
        for word in ["color", "colour", "running", "children", "British"] {
            assert_eq!(
                dictionary.get_word_metadata_str(word),
                FstDictionary::curated().get_word_metadata_str(word),
                "existing grammatical and dialect metadata must survive: {word}"
            );
        }
        for word in words {
            assert!(dictionary.contains_word_str(word), "{word}");
        }
        for typo in [
            "semigrop",
            "nonautonomus",
            "quasiliner",
            "nonautonomouss",
            "propogator",
            "hler",
        ] {
            assert!(!dictionary.contains_word_str(typo), "{typo}");
        }
        assert!(
            dictionary
                .fuzzy_match_str("semigrop", 1, 10)
                .iter()
                .any(|result| { result.word.iter().collect::<String>() == "semigroup" })
        );
    }

    #[test]
    #[ignore = "opt-in optimized dictionary parse/lint cost comparison"]
    fn math_dictionary_cost_measurement() {
        use harper_core::spell::Dictionary;
        if cfg!(debug_assertions) {
            panic!("run with --release");
        }
        fn measure(dictionary: Arc<impl Dictionary + 'static>, source: &str) -> u128 {
            let mut samples = Vec::new();
            for iteration in 0..8 {
                let started = std::time::Instant::now();
                let document = Document::new(source, &harper_typst::Typst, dictionary.as_ref());
                let mut linter = LintGroup::new_curated(Arc::clone(&dictionary), Dialect::British);
                std::hint::black_box(linter.lint(&document));
                if iteration >= 3 {
                    samples.push(started.elapsed().as_micros());
                }
            }
            samples.sort_unstable();
            samples[samples.len() / 2]
        }
        let source = "This is the the example.\n$ x^2 + y^2 = z^2 $\n".repeat(40);
        let baseline = measure(FstDictionary::curated(), &source);
        let supplemented = measure(Arc::clone(&WRITING_DICTIONARY), &source);
        eprintln!(
            "math-dictionary-cost arch={} profile=release bytes={} warmup=3 samples=5 baseline_us={baseline} supplemented_us={supplemented}",
            std::env::consts::ARCH,
            source.len()
        );
    }

    #[test]
    fn leading_indentation_is_not_prose_spacing_but_inline_spaces_and_typos_are() {
        for kind in [DocumentKind::Typst, DocumentKind::Tex] {
            let source = "This is a sentence\r\n    with a misspelld word.\r\n\t\tThis is  another sentence.";
            let issues = check(
                source,
                kind,
                Path::new("fixture"),
                true,
                false,
                crate::settings::WritingLanguage::British,
            );
            assert!(
                !issues
                    .iter()
                    .any(|d| d.message.contains("spaces") && d.location.unwrap().column <= 4),
                "{kind:?}: {issues:?}"
            );
            assert!(
                issues
                    .iter()
                    .any(|d| d.message.contains("spaces") && d.location.unwrap().line == 3),
                "{issues:?}"
            );
            assert!(
                issues
                    .iter()
                    .any(|d| d.location.is_some_and(|l| l.line == 2 && l.column == 12)),
                "typo coordinates must retain indentation: {issues:?}"
            );
        }
    }
    #[test]
    fn leading_indentation_is_ignored_including_multiline_strings() {
        for (kind, source) in [
            (DocumentKind::Typst, "    Hello world."),
            (DocumentKind::Tex, "\t\tHello world."),
            (DocumentKind::Typst, "#text(\"Hello\n    world.\")"),
        ] {
            let issues = check(
                source,
                kind,
                Path::new("fixture"),
                true,
                false,
                crate::settings::WritingLanguage::British,
            );
            assert!(issues.is_empty(), "{source:?}: {issues:?}");
        }
    }
    #[test]
    fn language_detection_uses_real_top_level_text_rules_and_explicit_overrides() {
        use crate::settings::WritingLanguage::{American, Auto, British};
        for (source, expected) in [
            (
                "#set text(lang: \"en\", region: \"us\")",
                Some(Dialect::American),
            ),
            (
                "#set text(lang: \"en\", region: \"gb\")",
                Some(Dialect::British),
            ),
            ("#set text(lang: \"uk\")", None),
            (
                "// #set text(lang: \"en\", region: \"us\")",
                Some(Dialect::British),
            ),
            (
                "#let demo() = { set text(region: \"us\") }",
                Some(Dialect::British),
            ),
            ("#set text(region: \"us\") if false", Some(Dialect::British)),
        ] {
            assert_eq!(
                writing_dialect(source, DocumentKind::Typst, Auto),
                expected,
                "{source}"
            );
            assert_eq!(
                writing_dialect(source, DocumentKind::Typst, British),
                Some(Dialect::British)
            );
            assert_eq!(
                writing_dialect(source, DocumentKind::Typst, American),
                Some(Dialect::American)
            );
        }
    }

    #[test]
    fn tex_math_boundaries_do_not_invent_prose_spacing() {
        let issues = check(
            "\\documentclass{article}\n\\begin{document}\nA sample with $\\alpha + \\alpha$.\n\\end{document}\n",
            DocumentKind::Tex,
            Path::new("fixture.tex"),
            true,
            false,
            crate::settings::WritingLanguage::Auto,
        );
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn formatted_prose_crossing_math_has_the_same_protected_projection() {
        for (kind, source) in [
            (
                DocumentKind::Typst,
                "#strong[She go to school every day. We estimate $u$.]",
            ),
            (
                DocumentKind::Tex,
                r"\textbf{She go to school every day. We estimate \(u\).}",
            ),
        ] {
            let selection =
                crate::liquid_grammar::Selection::new(source, kind, 0..source.chars().count())
                    .unwrap();
            let fragments: Vec<_> = selection
                .fragments
                .iter()
                .map(|fragment| fragment.text.as_str())
                .collect();
            assert_eq!(
                fragments,
                ["She go to school every day. We estimate x."],
                "formatting and equation syntax must stay out of model input: {kind:?}"
            );
            let edits = selection
                .map_corrections(
                    source,
                    &["She goes to school every day. We estimate x.".into()],
                )
                .unwrap();
            assert_eq!(edits.len(), 1, "{kind:?}: {edits:?}");
            let removed: String = source
                .chars()
                .skip(edits[0].range.start)
                .take(edits[0].range.len())
                .collect();
            assert_eq!(removed, "go");
            assert_eq!(edits[0].replacement, "goes");
            assert!(
                selection
                    .map_corrections(
                        source,
                        &["She goes to school every day. We estimate v.".into()],
                    )
                    .is_err(),
                "the equation placeholder must remain protected: {kind:?}"
            );
        }
    }

    #[test]
    fn formatted_tex_math_annotations_remain_prose_without_exposing_equations() {
        use harper_core::parsers::Parser;

        let source = r"\textbf{We estimate \(nonwordxyz + \text{This is is readable.}\) safely.}";
        let chars: Vec<_> = source.chars().collect();
        let tokens = Prose(DocumentKind::Tex).parse(&chars);
        let words: Vec<_> = tokens
            .iter()
            .filter(|token| token.kind.is_word())
            .map(|token| token.get_str(&chars))
            .collect();
        assert_eq!(
            words,
            ["We", "estimate", "This", "is", "is", "readable", "safely"],
            "formatting must preserve readable math annotations and hide equation symbols"
        );
        assert!(tokens.iter().any(|token| {
            token.kind.is_unlintable() && token.get_str(&chars).contains("nonwordxyz")
        }));
        let issues = check(
            source,
            DocumentKind::Tex,
            Path::new("fixture.tex"),
            true,
            false,
            crate::settings::WritingLanguage::Auto,
        );
        let repeated = source.find("is is").unwrap();
        assert!(
            issues.iter().any(|issue| {
                issue.location.is_some_and(|location| {
                    location.line == 1
                        && (repeated + 1..=repeated + "is is".len()).contains(&location.column)
                })
            }),
            "the admitted math annotation must still receive grammar checks: {issues:?}"
        );
        assert!(
            issues
                .iter()
                .all(|issue| !issue.message.contains("nonwordxyz")),
            "equation content must remain protected: {issues:?}"
        );
    }

    #[test]
    fn tex_delimited_math_is_not_prose_but_text_inside_it_is() {
        for (open, close) in [
            ("\\[", "\\]"),
            ("\\(", "\\)"),
            ("$", "$"),
            ("$$", "$$"),
            ("\\begin{align*}", "\\end{align*}"),
            ("\\begin{equation}", "\\end{equation}"),
        ] {
            let source = format!(
                "Prose before.\n{open} nonwordxyz + nonwordxyz\n\\text{{This is is readable.}} {close}\nThis is is prose."
            );
            let issues = check(
                &source,
                DocumentKind::Tex,
                Path::new("fixture.tex"),
                true,
                false,
                crate::settings::WritingLanguage::Auto,
            );
            assert!(
                issues.iter().all(|d| d.line() != Some(2)),
                "{open}: {issues:?}"
            );
            assert!(
                issues.iter().any(|d| d.line() == Some(3)),
                "math text {open}: {issues:?}"
            );
            assert!(
                issues.iter().any(|d| d.line() == Some(4)),
                "ordinary prose {open}: {issues:?}"
            );
        }
    }

    #[test]
    fn technical_arguments_display_math_and_names_are_not_spelling_errors() {
        let source = "#set text(lang: \"en\", region: \"gb\", font: \"NonsensicalFontName\")\nThe Leray theorem has the the consequence.\n$ nonwordxyz + nonwordxyz $\nThiss is ordinary prose.";
        let issues = check(
            source,
            DocumentKind::Typst,
            Path::new("fixture.typ"),
            true,
            false,
            crate::settings::WritingLanguage::Auto,
        );
        assert!(
            !issues
                .iter()
                .any(|d| d.location.unwrap().line == 1 || d.location.unwrap().line == 3)
        );
        assert!(!issues.iter().any(|d| d.message.contains("Leray")));
        assert!(
            issues.iter().any(|d| d.location.unwrap().line == 4),
            "{issues:?}"
        );
        assert!(issues.iter().any(|d| d.location.unwrap().line == 2));
        let tex = r"The Leray theorem. \[ nonwordxyz \] \begin{equation} nonwordxyz \end{equation}";
        assert!(
            !check(
                tex,
                DocumentKind::Tex,
                Path::new("fixture.tex"),
                true,
                false,
                crate::settings::WritingLanguage::Auto,
            )
            .iter()
            .any(|d| d.message.contains("nonwordxyz") || d.message.contains("Leray"))
        );
    }
    #[test]
    #[ignore = "opt-in optimized writing-check cost measurement"]
    fn writing_cost_measurement() {
        if cfg!(debug_assertions) {
            panic!("run with --release");
        }
        let source = "This is the the example.\n$ x^2 + y^2 = z^2 $\n".repeat(40);
        for (name, grammar, unicode) in [
            ("disabled", false, false),
            ("cold-grammar", true, false),
            ("warm-grammar", true, false),
            ("unicode", false, true),
        ] {
            let started = std::time::Instant::now();
            let results = check(
                &source,
                DocumentKind::Typst,
                Path::new("fixture.typ"),
                grammar,
                unicode,
                crate::settings::WritingLanguage::Auto,
            );
            eprintln!(
                "writing-cost {name} arch={} bytes={} elapsed_us={} diagnostics={}",
                std::env::consts::ARCH,
                source.len(),
                started.elapsed().as_micros(),
                results.len()
            );
        }
    }
    #[test]
    fn suspicious_unicode_locations_respect_multibyte_prose() {
        let issues = check(
            "正常中文\nаpple\u{200b}！",
            DocumentKind::Typst,
            Path::new("test.typ"),
            false,
            true,
            crate::settings::WritingLanguage::Auto,
        );
        assert_eq!(issues.len(), 3);
        assert_eq!(
            issues[0].location,
            Some(DiagnosticLocation { line: 2, column: 1 })
        );
        assert_eq!(issues[1].location.unwrap().column, 6);
        assert!(
            check(
                "普通中文 Ελληνικά русский",
                DocumentKind::Typst,
                Path::new("t.typ"),
                false,
                true,
                crate::settings::WritingLanguage::Auto,
            )
            .is_empty()
        );
    }
    #[test]
    fn grammar_checks_prose_but_skips_typesetting_math() {
        for (kind, source) in [
            (
                DocumentKind::Typst,
                "This is the the example.\n$ nonwordxyz + nonwordxyz $",
            ),
            (
                DocumentKind::Tex,
                "This is the the example.\n$ nonwordxyz + nonwordxyz $",
            ),
        ] {
            let issues = check(
                source,
                kind,
                Path::new("fixture"),
                true,
                false,
                crate::settings::WritingLanguage::Auto,
            );
            assert!(issues.iter().any(|issue| issue.location.unwrap().line == 1));
            assert!(
                !issues
                    .iter()
                    .any(|issue| issue.message.contains("nonwordxyz"))
            );
        }
    }
}
