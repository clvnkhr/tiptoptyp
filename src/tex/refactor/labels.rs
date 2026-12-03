//! Compiler-backed reference replacement and literal label insertion.
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::LazyLock,
};

use super::{Kind as TokenKind, Plan, Token, lex, math::group};
use crate::{
    delimiters::TexDelimiterIndex,
    project_index::ProjectIndex,
    tex::labels::{CompiledLabels, Kind, Prefixes, literal_key},
};

struct Syntax<'a> {
    source: &'a str,
    tokens: Vec<Token>,
    depths: Vec<usize>,
    conditional: Vec<bool>,
    delimiters: TexDelimiterIndex,
}

impl<'a> Syntax<'a> {
    fn new(source: &'a str) -> Result<Self, String> {
        let tokens = lex(source)?;
        let mut depth = 0_usize;
        let mut conditionals = 0_usize;
        let mut conditional = Vec::with_capacity(tokens.len());
        let depths = tokens
            .iter()
            .map(|token| {
                let before = depth;
                conditional.push(conditionals > 0);
                if depth == 0
                    && let Some(name) = token.kind.word()
                {
                    match name {
                        "fi" => conditionals = conditionals.saturating_sub(1),
                        "if" | "ifcat" | "ifnum" | "ifdim" | "ifodd" | "ifvmode" | "ifhmode"
                        | "ifmmode" | "ifinner" | "ifvoid" | "ifhbox" | "ifvbox" | "ifx"
                        | "ifeof" | "iftrue" | "iffalse" | "ifcase" | "ifdefined" | "ifcsname"
                        | "iffontchar" | "ifincsname" | "ifpdf" | "ifPDFTeX" | "ifxetex"
                        | "ifXeTeX" | "ifluatex" | "ifLuaTeX" | "ifTUTeX" => conditionals += 1,
                        _ => {}
                    }
                }
                match token.kind {
                    TokenKind::Open => depth += 1,
                    TokenKind::Close => depth = depth.saturating_sub(1),
                    _ => {}
                }
                before
            })
            .collect();
        Ok(Self {
            source,
            tokens,
            depths,
            conditional,
            delimiters: TexDelimiterIndex::new(source),
        })
    }

    fn token_at(&self, byte: usize) -> usize {
        self.tokens
            .partition_point(|token| token.bytes.start < byte)
    }

    fn optional(&self, at: usize) -> Result<Option<(&'a str, usize)>, ()> {
        let next = self.tokens[self.token_at(at)..]
            .iter()
            .find(|token| !matches!(token.kind, TokenKind::Space | TokenKind::Paragraph));
        if let Some(next) = next.filter(|token| token.kind == TokenKind::Character('[')) {
            return group(self.source, &self.delimiters, next.bytes.start, '[')
                .map(Some)
                .ok_or(());
        }
        Ok(None)
    }

    fn required(&self, at: usize) -> Option<(&'a str, usize)> {
        group(self.source, &self.delimiters, at, '{')
    }

    fn has_label(&self, range: Range<usize>) -> bool {
        self.tokens[self.token_at(range.start)..self.token_at(range.end)]
            .iter()
            .any(|token| token.kind.word() == Some("label"))
    }

    fn has_following_label(&self, at: usize) -> bool {
        self.tokens[self.token_at(at)..]
            .iter()
            .find(|token| !matches!(token.kind, TokenKind::Space | TokenKind::Paragraph))
            .is_some_and(|token| token.kind.word() == Some("label"))
    }

    fn environment(&self, open: &Range<usize>) -> Option<&'a str> {
        self.source[open.clone()]
            .strip_prefix(r"\begin")?
            .trim()
            .strip_prefix('{')?
            .strip_suffix('}')
            .map(str::trim)
    }

    fn text_scope(&self, start: usize) -> bool {
        let at = self.token_at(start);
        let Some(token) = self.tokens.get(at) else {
            return false;
        };
        if token.bytes.start != start
            || !matches!(token.kind, TokenKind::Character(_))
            || self.depths[at] != 0
            || self.conditional[at]
            || self.delimiters.math_at_caret(start)
        {
            return false;
        }
        self.delimiters
            .enclosing_pair_at(start)
            .is_none_or(|[open, _]| {
                // Parenthesized references are text delimiters. Other paired
                // text delimiters can be optional arguments to commands.
                self.environment(&open).is_some() || &self.source[open] == "("
            })
    }

    fn outside_optional_argument(&self, start: usize) -> bool {
        self.delimiters
            .enclosing_pair_at(start)
            .is_none_or(|[open, _]| &self.source[open] != "[")
    }
}

struct Anchor {
    kind: Kind,
    region: Range<usize>,
    insert_at: usize,
    existing: bool,
}

fn title_anchor(
    syntax: &Syntax<'_>,
    token: &Token,
    kind: Kind,
    start: usize,
    enclosing: Option<Range<usize>>,
) -> Option<Anchor> {
    let start = syntax.optional(start).ok()?.map_or(start, |(_, end)| end);
    let (_, end) = syntax.required(start)?;
    let region = enclosing.unwrap_or(token.bytes.start..end);
    let existing = syntax.has_label(region.clone()) || syntax.has_following_label(end);
    Some(Anchor {
        kind,
        region,
        insert_at: end,
        existing,
    })
}

fn labels_in(source: &str, syntax: &Syntax<'_>) -> HashSet<String> {
    syntax
        .tokens
        .iter()
        .filter_map(|token| {
            (token.kind.word() == Some("label"))
                .then(|| syntax.required(token.consumed_end))
                .flatten()
                .map(|(name, _)| name.trim())
                .filter(|name| literal_key(name))
                .map(str::to_owned)
        })
        .chain(
            // Unnumbering preserves the key in a reversible comment.
            source.lines().filter_map(|line| {
                let (_, payload) = line.split_once(r"% ttt:label \label{")?;
                let name = payload.strip_suffix('}')?;
                literal_key(name).then(|| name.to_owned())
            }),
        )
        .collect()
}

fn equation_rows(
    syntax: &Syntax<'_>,
    open: Range<usize>,
    close: Range<usize>,
    name: &str,
) -> Vec<Anchor> {
    let start = if name == "alignat" {
        let Some((_, end)) = syntax.required(open.end) else {
            return Vec::new();
        };
        end
    } else {
        open.end
    };
    let end = syntax.token_at(close.start);
    let body = &syntax.tokens[syntax.token_at(start)..end];
    let split_rows = !matches!(name, "equation" | "multline");
    let mut rows = Vec::new();
    let mut start_byte = open.start;
    let mut start_token = 0;
    for (row_end, end_byte, next_byte) in body
        .iter()
        .enumerate()
        .filter_map(|(i, token)| {
            (split_rows
                && token.kind == TokenKind::Symbol('\\')
                && syntax
                    .delimiters
                    .enclosing_pair_at(token.bytes.start)
                    .is_some_and(|pair| pair == [open.clone(), close.clone()]))
            .then_some((i, token.bytes.start, token.bytes.end))
        })
        .chain([(body.len(), close.end, close.end)])
    {
        let row = &body[start_token..row_end];
        let skip = row
            .iter()
            .any(|token| matches!(token.kind.word(), Some("notag" | "nonumber")));
        let last = row
            .iter()
            .rfind(|token| !matches!(token.kind, TokenKind::Space | TokenKind::Paragraph));
        if !skip && let Some(last) = last {
            rows.push(Anchor {
                kind: Kind::Equation,
                region: start_byte..end_byte,
                insert_at: last.bytes.end,
                existing: row.iter().any(|token| token.kind.word() == Some("label")),
            });
        }
        if row_end == body.len() {
            break;
        }
        start_byte = next_byte;
        start_token = row_end + 1;
        if let Some(star) = body.get(start_token)
            && star.kind == TokenKind::Character('*')
        {
            start_byte = star.bytes.end;
            start_token += 1;
        }
        match syntax.optional(start_byte) {
            Ok(Some((_, end))) if end <= close.start => {
                start_byte = end;
                start_token = syntax.token_at(end) - syntax.token_at(start);
            }
            Ok(None) => {}
            _ => return Vec::new(),
        }
    }
    rows
}

fn anchors(syntax: &Syntax<'_>) -> Vec<Anchor> {
    let mut kinds = HashMap::new();
    let mut floats = HashSet::new();
    let mut result = Vec::new();
    let mut secnumdepth = 3_i8;
    let mut mainmatter = true;
    for (at_token, token) in syntax.tokens.iter().enumerate() {
        let Some(name) = token
            .kind
            .word()
            .filter(|_| syntax.depths[at_token] == 0 && !syntax.conditional[at_token])
        else {
            continue;
        };
        let at = token.bytes.start;
        let end = token.consumed_end;
        let starred = syntax.source[end..].starts_with('*');
        if name == "newtheorem" {
            if let Some((env, env_end)) = syntax.required(end + usize::from(starred)) {
                let title_start = syntax
                    .optional(env_end)
                    .ok()
                    .flatten()
                    .map_or(env_end, |(_, end)| end);
                let kind = (!starred)
                    .then(|| {
                        syntax
                            .required(title_start)
                            .and_then(|(title, _)| Kind::named(title.trim()))
                            .or_else(|| Kind::environment(env.trim()))
                    })
                    .flatten();
                kinds.insert(env.trim(), kind);
            }
        } else if name == "documentclass" {
            let class_start = syntax
                .optional(end)
                .ok()
                .flatten()
                .map_or(end, |(_, end)| end);
            if let Some(("book" | "report", _)) = syntax.required(class_start) {
                secnumdepth = 2;
            }
        } else if name == "setcounter"
            && let Some(("secnumdepth", value)) = syntax.required(end)
            && let Some((number, _)) = syntax.required(value)
            && let Ok(depth) = number.trim().parse()
        {
            secnumdepth = depth;
        } else if matches!(name, "frontmatter" | "mainmatter" | "backmatter") {
            mainmatter = name == "mainmatter";
        } else if let Some(kind) = Kind::heading(name) {
            if !starred
                && heading_level(kind) <= secnumdepth
                && (mainmatter || kind != Kind::Chapter)
                && syntax.outside_optional_argument(at)
                && !syntax.delimiters.math_at_caret(at)
                && let Some(anchor) = title_anchor(syntax, token, kind, end, None)
            {
                result.push(anchor);
            }
        } else if name == "begin" {
            let Some([open, close]) = syntax.delimiters.pair_at(at) else {
                continue;
            };
            let Some(env) = syntax.environment(&open) else {
                continue;
            };
            let Some(kind) = kinds
                .get(env)
                .copied()
                .unwrap_or_else(|| Kind::environment(env))
            else {
                continue;
            };
            match kind {
                Kind::Figure | Kind::Table => {}
                Kind::Equation => result.extend(equation_rows(syntax, open, close, env)),
                _ => {
                    let Ok(optional) = syntax.optional(open.end) else {
                        continue;
                    };
                    let end = optional.map_or(open.end, |(_, end)| end);
                    result.push(Anchor {
                        kind,
                        region: open.start..close.end,
                        insert_at: end,
                        existing: syntax.has_label(open.end..close.start),
                    });
                }
            }
        } else if name == "caption" && !starred {
            let Some([open, close]) = syntax.delimiters.enclosing_pair_at(at) else {
                continue;
            };
            let Some(kind @ (Kind::Figure | Kind::Table)) =
                syntax.environment(&open).and_then(Kind::environment)
            else {
                continue;
            };
            // Multiple captions in one float require a choice of counter scope.
            if floats.insert(open.start) {
                if let Some(anchor) =
                    title_anchor(syntax, token, kind, end, Some(open.start..close.end))
                {
                    result.push(anchor);
                }
            } else if let Some(anchor) = result
                .iter_mut()
                .rev()
                .find(|anchor| anchor.region.start == open.start)
            {
                anchor.existing = true;
            }
        } else if name == "captionof"
            && !starred
            && let Some((counter, end)) = syntax.required(end)
            && let Some(kind @ (Kind::Figure | Kind::Table)) = Kind::environment(counter.trim())
            && let Some(anchor) = title_anchor(syntax, token, kind, end, None)
        {
            result.push(anchor);
        }
    }
    result
}

fn heading_level(kind: Kind) -> i8 {
    match kind {
        Kind::Part | Kind::Chapter => 0,
        Kind::Section => 1,
        Kind::Subsection => 2,
        Kind::Subsubsection => 3,
        Kind::Paragraph => 4,
        Kind::Subparagraph => 5,
        _ => unreachable!("heading kind"),
    }
}

fn anchor_at(anchors: &[Anchor], caret: usize) -> Option<usize> {
    anchors
        .iter()
        .enumerate()
        .filter(|(_, anchor)| anchor.region.contains(&caret) || anchor.region.end == caret)
        .min_by_key(|(_, anchor)| anchor.region.len())
        .map(|(index, _)| index)
}

pub(crate) fn missing_labels(source: &str, caret: usize) -> (bool, bool) {
    let Ok(syntax) = Syntax::new(source) else {
        return (false, false);
    };
    let anchors = anchors(&syntax);
    let here = !syntax.delimiters.ignored_at_caret(caret)
        && anchor_at(&anchors, caret).is_some_and(|index| !anchors[index].existing);
    (here, anchors.iter().any(|anchor| !anchor.existing))
}

pub(crate) fn add(
    source: &str,
    caret: Option<usize>,
    prefixes: &Prefixes,
    project: &ProjectIndex,
    compiled: Option<&CompiledLabels>,
) -> Result<Plan, String> {
    prefixes.validate()?;
    let syntax = Syntax::new(source)?;
    let mut seen = labels_in(source, &syntax);
    seen.extend(project.tags.iter().map(|tag| tag.label.clone()));
    if let Some(compiled) = compiled {
        seen.extend(compiled.keys().map(str::to_owned));
    }
    let mut anchors = anchors(&syntax);
    if let Some(caret) = caret {
        let index = (!syntax.delimiters.ignored_at_caret(caret))
            .then(|| anchor_at(&anchors, caret))
            .flatten()
            .ok_or("Place the caret at a numbered section, theorem, caption or equation.")?;
        let anchor = anchors.swap_remove(index);
        if anchor.existing {
            return Err("This item already has a label or needs manual labeling.".into());
        }
        anchors = vec![anchor];
    }
    anchors.retain(|anchor| !anchor.existing);
    anchors.sort_unstable_by_key(|anchor| anchor.insert_at);

    let mut edits = Vec::new();
    let mut next = HashMap::new();
    for anchor in anchors {
        let prefix = prefixes.get(anchor.kind);
        let serial = next.entry(prefix).or_insert(1_usize);
        let key = loop {
            let key = format!("{prefix}{serial}");
            *serial += 1;
            if seen.insert(key.clone()) {
                break key;
            }
        };
        edits.push((
            anchor.insert_at..anchor.insert_at,
            format!(r"\label{{{key}}}"),
        ));
    }
    if edits.is_empty() {
        return Err("No eligible missing labels found in this file.".into());
    }
    Ok(edit_plan(source, edits, "Add TeX labels"))
}

static REFERENCE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(
        r"(?ix)\b(?P<kind>[a-z]+)[\ \t~]+(?P<number>(?:[a-z]+\.)?\d+(?:\.\d+)*|[ivxlcdm]+)\b|\((?P<equation>(?:[a-z]+\.)?\d+(?:\.\d+)*)\)"
    ).unwrap()
});

pub(crate) fn convert_reference(
    source: &str,
    caret: usize,
    prefixes: &Prefixes,
    project: &ProjectIndex,
    compiled: &CompiledLabels,
) -> Result<Plan, String> {
    let syntax = Syntax::new(source)?;
    let mut reference = None;
    for capture in REFERENCE.captures_iter(source) {
        let whole = capture.get(0).unwrap();
        if !((whole.start()..=whole.end()).contains(&caret) && syntax.text_scope(whole.start())) {
            continue;
        }
        if let Some(number) = capture.name("number") {
            if let Some(kind) = capture
                .name("kind")
                .and_then(|name| Kind::named(name.as_str()))
            {
                if source[number.end()..].starts_with(|ch: char| ch.is_alphanumeric() || ch == '_')
                {
                    continue;
                }
                reference = Some((kind, number.as_str(), number.range(), false));
            }
        } else if let Some(number) = capture.name("equation") {
            reference = Some((Kind::Equation, number.as_str(), whole.range(), true));
        }
        if reference.is_some() {
            break;
        }
    }
    let (kind, number, range, equation) = reference
        .ok_or("Place the caret on a numbered reference such as Theorem 3.12 or (4.1).")?;
    let mut source_kinds = HashMap::new();
    for tag in &project.tags {
        source_kinds
            .entry(tag.label.as_str())
            .and_modify(|(_, unique)| *unique = false)
            .or_insert((tag.tex_kind, true));
    }
    let mut candidates = compiled.keys().filter(|&key| {
        let (source_kind, unique) = source_kinds.get(key).copied().unwrap_or((None, true));
        let Some(label) = compiled.displayed(key, source_kind, project.tex_mathtools) else {
            return false;
        };
        unique
            && literal_key(key)
            && label.number == number
            && source_kind
                .or(label.kind)
                .or_else(|| prefixes.classify(key))
                == Some(kind)
    });
    let key = candidates
        .next()
        .ok_or_else(|| format!("No compiled label matches {} {number}.", kind.title()))?;
    if candidates.next().is_some() {
        return Err(format!(
            "Several labels match {} {number}. Choose the label manually.",
            kind.title()
        ));
    }
    let command = if equation { r"\eqref" } else { r"\ref" };
    let mut plan = edit_plan(
        source,
        vec![(range, format!("{command}{{{key}}}"))],
        "Convert numbered reference",
    );
    if equation
        && !project
            .packages
            .iter()
            .any(|package| matches!(package.as_str(), "amsmath" | "mathtools"))
    {
        let mut required = crate::tex::imports::Requirements::default();
        required.package("amsmath");
        let mut cursor = [plan.replacement[..plan.selection.start].chars().count()];
        crate::tex::imports::ensure(&mut plan.replacement, &mut cursor, &required)?;
        let at = plan
            .replacement
            .char_indices()
            .nth(cursor[0])
            .map_or(plan.replacement.len(), |(at, _)| at);
        plan.selection = at..at;
    }
    Ok(plan)
}

fn edit_plan(source: &str, edits: Vec<(Range<usize>, String)>, label: &str) -> Plan {
    let mut replacement = String::with_capacity(source.len());
    let selection = edits[0].0.start;
    let mut at = 0;
    for (range, text) in &edits {
        replacement.push_str(&source[at..range.start]);
        replacement.push_str(text);
        at = range.end;
    }
    replacement.push_str(&source[at..]);
    Plan {
        original: source.into(),
        replacement,
        selection: selection..selection,
        label: label.into(),
        occurrences: edits.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tex::labels::{AuxRecord, aux_record};
    use std::{collections::BTreeMap, fs};

    fn compiled(aux: &str) -> CompiledLabels {
        let mut labels = CompiledLabels::default();
        for record in aux.lines().filter_map(aux_record) {
            if let AuxRecord::Label(key, label) = record {
                labels.record(key, label);
            }
        }
        labels
    }

    #[test]
    fn creates_unique_labels_in_the_numbered_scope_without_touching_ignored_source() {
        let source = r"\documentclass{book}
\newtheorem{result}{Theorem}
\newtheorem*{lemma}{Lemma}
\begin{document}
\frontmatter
\chapter{Preface}
\mainmatter
\chapter{Background}
\section[Short]{A \emph{café}}
\section{A café}

\label{old}
\section*{Unnumbered}
\subsubsection{Below the depth}
% \section{Comment}
\verb|\section{Literal}|
\iffalse\section{Disabled}\fi
\begin{result}% heading trivia
[Important]
Statement.
\end{result}
\begin{lemma}
Unnumbered.
\end{lemma}
\begin{figure}
\caption[Short]{A picture}
\end{figure}
\begin{align}
a &= b \iff c \\[2pt]
d &= e \notag \\
f &= g \label{eq:current}
\end{align}
\end{document}
";
        let mut prefixes = Prefixes::default();
        *prefixes.get_mut(Kind::Section) = "heading:".into();
        let labels = compiled(r"\newlabel{heading:1}{{1}{2}}");
        let plan = add(
            source,
            None,
            &prefixes,
            &ProjectIndex::default(),
            Some(&labels),
        )
        .unwrap();
        let expected = source
            .replace(
                r"\chapter{Background}",
                r"\chapter{Background}\label{chap:1}",
            )
            .replace(
                r"\section[Short]{A \emph{café}}",
                r"\section[Short]{A \emph{café}}\label{heading:2}",
            )
            .replace("[Important]", r"[Important]\label{thm:1}")
            .replace(
                r"\caption[Short]{A picture}",
                r"\caption[Short]{A picture}\label{fig:1}",
            )
            .replace(r"a &= b \iff c", r"a &= b \iff c\label{eq:1}");
        assert_eq!(plan.preview(), expected);
        assert_eq!(plan.occurrences(), 5);
        assert!(
            add(
                &expected,
                None,
                &prefixes,
                &ProjectIndex::default(),
                Some(&labels)
            )
            .is_err()
        );
        assert!(
            add(
                source,
                source.find("d &= e"),
                &prefixes,
                &ProjectIndex::default(),
                Some(&labels)
            )
            .is_err()
        );
    }

    #[test]
    fn numeric_keys_reserve_current_included_compiled_and_reversible_labels() {
        let root = tempfile::tempdir().unwrap();
        let main = root.path().join("main.tex");
        let source = r"\documentclass{article}
\begin{document}
\section{Existing}\label{sec:1}
\input{included}
% ttt:label \label{sec:4}
\section{First new heading}
\section{Second new heading}
\end{document}";
        fs::write(&main, source).unwrap();
        fs::write(
            root.path().join("included.tex"),
            r"\section{Included}\label{sec:3}",
        )
        .unwrap();
        let project = crate::project_index::analyze_project(root.path(), &main, &BTreeMap::new());
        let compiled = compiled(r"\newlabel{sec:2}{{7.2}{1}}");
        let prefixes = Prefixes::default();
        let plan = add(source, None, &prefixes, &project, Some(&compiled)).unwrap();
        assert_eq!(plan.occurrences(), 2);
        assert_eq!(
            plan.preview(),
            source
                .replace("{First new heading}", r"{First new heading}\label{sec:5}")
                .replace("{Second new heading}", r"{Second new heading}\label{sec:6}")
        );
        let second = add(
            source,
            source.find("Second new heading"),
            &prefixes,
            &project,
            Some(&compiled),
        )
        .unwrap();
        assert_eq!(
            second.preview(),
            source.replace("{Second new heading}", r"{Second new heading}\label{sec:5}")
        );
    }

    #[test]
    fn reference_conversion_uses_compiler_numbers_and_the_useful_source_counter_kind() {
        let root = tempfile::tempdir().unwrap();
        let main = root.path().join("main.tex");
        let source = r"\documentclass{article}
\usepackage{amsmath}
\input{result}
\begin{document}
See Lemma 3.12 and (4.1).
% Lemma 3.12
\verb|Lemma 3.12|
$\text{Lemma 3.12}$
\iffalse Lemma 3.12 \fi
\end{document}";
        fs::write(&main, source).unwrap();
        fs::write(
            root.path().join("result.tex"),
            r"\begin{lemma}\label{shared}Statement.\end{lemma}
\begin{equation}\label{arbitrary}x=y\end{equation}",
        )
        .unwrap();
        let project = crate::project_index::analyze_project(root.path(), &main, &BTreeMap::new());
        let labels = compiled(
            r"\newlabel{shared}{{3.12}{1}{}{theorem.3.12}{}}
\newlabel{arbitrary}{{4.1}{1}}",
        );
        let prefixes = Prefixes::default();
        let plan = convert_reference(
            source,
            source.find("3.12").unwrap(),
            &prefixes,
            &project,
            &labels,
        )
        .unwrap();
        assert_eq!(
            plan.preview(),
            source.replacen("Lemma 3.12", r"Lemma \ref{shared}", 1)
        );
        let plan = convert_reference(
            source,
            source.find("4.1").unwrap(),
            &prefixes,
            &project,
            &labels,
        )
        .unwrap();
        assert_eq!(
            plan.preview(),
            source.replacen("(4.1)", r"\eqref{arbitrary}", 1)
        );
        for skipped in ["% Lemma", r"\verb|Lemma", r"\text{Lemma", r"\iffalse Lemma"] {
            let caret = source.find(skipped).unwrap() + skipped.len();
            assert!(
                convert_reference(source, caret, &prefixes, &project, &labels).is_err(),
                "{skipped}"
            );
        }
        let ambiguous = compiled(
            r"\newlabel{shared}{{3.12}{1}}
\newlabel{lem:other}{{3.12}{2}}",
        );
        assert!(
            convert_reference(
                source,
                source.find("3.12").unwrap(),
                &prefixes,
                &project,
                &ambiguous
            )
            .unwrap_err()
            .contains("Several labels")
        );
    }

    #[test]
    fn equation_references_supply_amsmath_in_the_editable_preamble() {
        let source = r"\documentclass{article}
\begin{document}
See (1).
\end{document}";
        let labels = compiled(r"\newlabel{eq:direct}{{1}{1}}");
        let plan = convert_reference(
            source,
            source.find("(1)").unwrap(),
            &Prefixes::default(),
            &ProjectIndex::default(),
            &labels,
        )
        .unwrap();
        assert!(plan.preview().contains(r"\usepackage{amsmath}"));
        assert!(plan.preview().contains(r"See \eqref{eq:direct}."));
        assert_eq!(
            &plan.preview()[plan.selection.start..][..r"\eqref".len()],
            r"\eqref",
        );
    }
}
