//! Turn a selected token pattern into a fresh command and verify every use.
use super::*;

pub(super) struct PreambleMetadata {
    pub(super) end: usize,
    pub(super) theorem: Option<String>,
}

/// These literal declarations do not change token reading in the document.
/// Their arguments are stored package metadata, never replacement targets.
pub(super) fn preamble_metadata(
    analysis: &Analysis,
    at: usize,
    name: &str,
) -> Result<Option<PreambleMetadata>, String> {
    let mut next = at + 1;
    let mut theorem = None;
    match name {
        "newtheorem" => {
            if analysis
                .tokens
                .get(next)
                .is_some_and(|token| token.kind == Kind::Character('*'))
            {
                next += 1;
            }
            let environment = analysis.argument(next)?;
            theorem = Some(analysis.literal(&environment.inner)?);
            let shared = analysis.optional(environment.end)?;
            let title =
                analysis.argument(shared.as_ref().map_or(environment.end, |arg| arg.end))?;
            next = if shared.is_some() {
                title.end
            } else {
                analysis
                    .optional(title.end)?
                    .map_or(title.end, |arg| arg.end)
            };
        }
        "DeclareFieldFormat" => {
            if let Some(types) = analysis.optional(next)? {
                next = types.end;
            }
            next = analysis.argument(analysis.argument(next)?.end)?.end;
        }
        "newbibmacro" | "renewbibmacro" | "providebibmacro" => {
            next = analysis.argument(next)?.end;
            if let Some(arity) = analysis.optional(next)? {
                next = analysis
                    .optional(arity.end)?
                    .map_or(arity.end, |arg| arg.end);
            }
            next = analysis.argument(next)?.end;
        }
        "newcounter" => {
            next = analysis.argument(next)?.end;
            next = analysis.optional(next)?.map_or(next, |arg| arg.end);
        }
        "numberwithin" => next = analysis.argument(analysis.argument(next)?.end)?.end,
        "mathtoolsset" | "theoremstyle" | "usetikzlibrary" => next = analysis.argument(next)?.end,
        _ => return Ok(None),
    }
    // A declaration can store executable arguments for later. Admit literal
    // options and these known renderers, so a stored local command or hidden
    // definitions and imports cannot change the meaning of extracted calls.
    for token in &analysis.tokens[at + 1..next] {
        if let Some(command) = token.kind.word()
            && !(name == "newtheorem"
                && signature(command)
                    .is_some_and(|(arguments, _, transparent)| arguments > 0 && transparent)
                || matches!(
                    name,
                    "DeclareFieldFormat" | "newbibmacro" | "renewbibmacro" | "providebibmacro"
                ) && matches!(
                    command,
                    "mkbibemph" | "mkbibitalic" | "mkbibbold" | "mkbibquote"
                ))
        {
            return Err(format!(
                "The behavior of \\{command} inside \\{name} is unknown."
            ));
        }
        if let Kind::Symbol(symbol) = token.kind
            && symbol_signature(symbol).is_none()
        {
            return Err(format!(
                "The behavior of \\{symbol} inside \\{name} is unknown."
            ));
        }
    }
    Ok(Some(PreambleMetadata { end: next, theorem }))
}

pub(super) fn document_command(name: &str) -> Option<(usize, bool, bool)> {
    match name {
        "printbibliography" => Some((0, true, false)),
        "todo" => Some((1, true, false)),
        "nocite" | "autoref" | "cref" | "Cref" => Some((1, false, false)),
        _ => None,
    }
}

fn is_declared_command(analysis: &Analysis, name: &str) -> bool {
    analysis.preamble_metadata.iter().any(|range| {
        let Some(declaration @ ("newtheorem" | "newcounter")) =
            analysis.tokens[range.start].kind.word()
        else {
            return false;
        };
        let start = range.start + 1;
        let starred = analysis.tokens[start].kind == Kind::Character('*');
        let Ok(argument) = analysis.argument(start + usize::from(starred)) else {
            return false;
        };
        let Ok(declared) = analysis.literal(&argument.inner) else {
            return false;
        };
        (declaration == "newtheorem"
            && (name == declared || name.strip_prefix("end") == Some(declared.as_str())))
            || name.strip_prefix("the") == Some(declared.as_str())
    })
}

pub(crate) fn can_extract(source: &str, selection: Range<usize>) -> bool {
    Analysis::new(source)
        .is_ok_and(|analysis| selection_tokens(source, &analysis, selection).is_ok())
}

pub(crate) fn draft_declaration(
    source: &str,
    selection: Range<usize>,
    name: &str,
) -> Result<String, String> {
    let analysis = Analysis::new(source)?;
    let range = selection_tokens(source, &analysis, selection)?;
    let body = render(&kinds(&analysis.tokens[range]))?;
    Ok(format!("\\newcommand{{\\{name}}}{{{body}}}"))
}

/// Return the complete selected tokens, including a following real TeX space
/// when adjacent to the selection. The draft keeps that space in the body so
/// a zero-argument control word does not swallow it in text.
fn selection_tokens(
    source: &str,
    analysis: &Analysis,
    bytes: Range<usize>,
) -> Result<Range<usize>, String> {
    if bytes.is_empty() || source.get(bytes.clone()).is_none() {
        return Err("Select a complete expression to extract.".into());
    }
    let start = analysis
        .tokens
        .partition_point(|token| token.bytes.end <= bytes.start);
    let mut end = analysis
        .tokens
        .partition_point(|token| token.bytes.start < bytes.end);
    if start == end
        || analysis.tokens[start].bytes.start < bytes.start
        || analysis.tokens[end - 1].bytes.end > bytes.end
    {
        return Err("The selection splits a TeX command or token.".into());
    }
    if analysis.contains_comment(&bytes) {
        return Err("Select the expression without comments or suppression markers.".into());
    }
    if analysis
        .tokens
        .get(end)
        .is_some_and(|token| token.kind == Kind::Space && token.bytes.start == bytes.end)
    {
        end += 1;
    }
    let range = start..end;
    check_expression(analysis, &range)?;
    let delimiters = TexDelimiterIndex::new(source);
    if delimiters.math_at_caret(analysis.tokens[start].bytes.start)
        != delimiters.math_at_caret(analysis.tokens[end - 1].bytes.end.saturating_sub(1))
    {
        return Err("The selection crosses a math boundary.".into());
    }
    Ok(range)
}

fn check_expression(analysis: &Analysis, range: &Range<usize>) -> Result<(), String> {
    let document = analysis
        .document
        .as_ref()
        .ok_or("Extraction needs a complete literal \\begin{document} ... \\end{document} file.")?;
    if range.start <= document.start || range.end >= document.end {
        return Err("Select an expression inside the document body.".into());
    }
    analysis.admits(range)?;
    if analysis.contains_comment(
        &(analysis.tokens[range.start].bytes.start..analysis.tokens[range.end - 1].bytes.end),
    ) {
        return Err("Select the expression without comments or suppression markers.".into());
    }
    for at in range.clone() {
        if analysis.mates[at].is_some_and(|mate| !range.contains(&mate)) {
            return Err("The selection crosses a brace group boundary.".into());
        }
        if ends_capture(&analysis.tokens[at].kind) {
            return Err("Select the expression without math delimiters, alignment marks, paragraph breaks, or literal contents.".into());
        }
    }
    Ok(())
}

fn ends_capture(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Paragraph
            | Kind::Opaque
            | Kind::Character('$' | '#' | '&')
            | Kind::Symbol('(' | ')' | '[' | ']' | '\\')
    ) || matches!(kind.word(), Some("begin" | "end"))
}

struct Declaration {
    analysis: Analysis,
    definition: Definition,
}

impl Declaration {
    fn parse(text: &str) -> Result<Self, String> {
        let analysis = Analysis::lexical(text)?;
        let start = analysis
            .tokens
            .iter()
            .position(|token| !matches!(token.kind, Kind::Space | Kind::Paragraph));
        let Some(start) = start.filter(|&at| analysis.tokens[at].kind.word() == Some("newcommand"))
        else {
            return Err("Enter one complete \\newcommand definition.".into());
        };
        let definition = analysis.definition(start, true)?;
        if definition.default.is_some()
            || !analysis.comments.is_empty()
            || analysis.tokens[definition.tokens.end..]
                .iter()
                .any(|token| !matches!(token.kind, Kind::Space | Kind::Paragraph))
        {
            return Err(
                "Enter one \\newcommand definition with required arguments and no comments.".into(),
            );
        }
        Ok(Self {
            analysis,
            definition,
        })
    }
}

/// Replace a selection in the editable body with the next parameter. Keep
/// its braces in the template when the selected tokens do not include them.
pub(crate) fn make_argument(text: &str, selection: Range<usize>) -> Result<String, String> {
    let Declaration {
        analysis,
        definition,
    } = Declaration::parse(text)?;
    let count = definition.arguments + 1;
    if count > 9 {
        return Err("TeX commands can have up to nine arguments.".into());
    }
    let tokens = &analysis.tokens;
    let start = tokens.partition_point(|token| token.bytes.end <= selection.start);
    let end = tokens.partition_point(|token| token.bytes.start < selection.end);
    if selection.is_empty()
        || !definition.body.contains(&start)
        || end <= start
        || end > definition.body.end
        || tokens[start].bytes.start != selection.start
        || tokens[end - 1].bytes.end != selection.end
        || (start..end).any(|at| {
            analysis.mates[at].is_some_and(|mate| !(start..end).contains(&mate))
                || ends_capture(&tokens[at].kind)
        })
        || start > definition.body.start && tokens[start - 1].kind == Kind::Character('#')
    {
        return Err("Select complete literal TeX tokens inside the command body.".into());
    }
    let command_name = analysis.argument(
        definition.tokens.start
            + 1
            + usize::from(
                tokens
                    .get(definition.tokens.start + 1)
                    .is_some_and(|token| token.kind == Kind::Character('*')),
            ),
    )?;
    let arity = if let Some(arity) = analysis.optional(command_name.end)? {
        tokens[arity.consumed.start].bytes.start..tokens[arity.consumed.end - 1].bytes.end
    } else {
        let at = tokens[definition.body.start - 1].bytes.start;
        at..at
    };
    let mut result = text.to_owned();
    result.replace_range(selection, &format!("#{count}"));
    result.replace_range(arity, &format!("[{count}]"));
    Ok(result)
}

#[derive(Debug)]
enum Part {
    Literal(Vec<Kind>),
    Capture(usize),
    ProtectedScript(usize),
}

fn pattern(declaration: &Declaration) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    let mut literal = Vec::new();
    let mut parameters = [false; 9];
    let mut body = declaration.analysis.tokens[declaration.definition.body.clone()]
        .iter()
        .peekable();
    while let Some(token) = body.next() {
        if token.kind == Kind::Character('#') {
            let slot = match body.next().map(|token| &token.kind) {
                Some(Kind::Character(n @ '1'..='9')) => *n as usize - '1' as usize,
                _ => return Err("Use parameter markers #1 through #9.".into()),
            };
            if literal.is_empty() && matches!(parts.last(), Some(Part::Capture(_))) {
                return Err(
                    "Separate adjacent arguments with literal TeX so each match has a boundary."
                        .into(),
                );
            }
            // Only an entire script parameter has optional outer braces.
            // In particular, keep both braces around a tuple like _{#2,#3}.
            let protected = matches!(
                literal.as_slice(),
                [.., Kind::Character('^' | '_'), Kind::Open]
            ) && body.peek().is_some_and(|t| t.kind == Kind::Close);
            if protected {
                literal.pop();
                body.next();
            }
            if !literal.is_empty() {
                parts.push(Part::Literal(std::mem::take(&mut literal)));
            }
            parts.push(if protected {
                Part::ProtectedScript(slot)
            } else {
                Part::Capture(slot)
            });
            parameters[slot] = true;
        } else {
            literal.push(token.kind.clone());
        }
    }
    if !literal.is_empty() {
        parts.push(Part::Literal(literal));
    }
    if parameters[..declaration.definition.arguments].contains(&false) {
        return Err("Use each declared argument in the command body.".into());
    }
    if !parts.iter().any(|part| {
        matches!(part, Part::Literal(tokens)
        if tokens.iter().any(|kind| !matches!(kind, Kind::Space | Kind::Open | Kind::Close)))
    }) {
        return Err("Keep at least one literal token in the expression to match.".into());
    }
    Ok(parts)
}

#[derive(Default, Clone)]
struct Captures {
    arguments: [Option<Range<usize>>; 9],
    // Bare atoms whose only permitted expansion change is adding one
    // pair of script braces, checked in the round trip below.
    protected: Vec<usize>,
}

/// Ordered token matching with balanced captures. A following literal bounds
/// a variable capture, a script takes one token or group, and a trailing
/// capture uses the number of top-level tokens or groups in the sample.
struct Matcher<'a> {
    analysis: &'a Analysis,
    pattern: &'a [Part],
    budget: usize,
}

impl Matcher<'_> {
    fn charge(&mut self, steps: usize) -> Result<(), String> {
        self.budget = self
            .budget
            .checked_sub(steps)
            .ok_or("This expression matches too broadly. Keep more of it literal.")?;
        Ok(())
    }

    fn equal(&mut self, at: usize, limit: usize, literal: &[Kind]) -> Result<bool, String> {
        if literal.len() > limit.saturating_sub(at) {
            return Ok(false);
        }
        for (token, kind) in self.analysis.tokens[at..at + literal.len()]
            .iter()
            .zip(literal)
        {
            self.charge(1)?;
            if token.kind != *kind {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn atom_end(&mut self, at: usize, limit: usize) -> Result<Option<usize>, String> {
        if at >= limit {
            return Ok(None);
        }
        let token = &self.analysis.tokens[at];
        if ends_capture(&token.kind) || token.kind == Kind::Close {
            return Ok(None);
        }
        self.charge(1)?;
        let end = match token.kind {
            Kind::Open => self.analysis.mates[at].expect("balanced token index") + 1,
            _ => at + 1,
        };
        Ok((end <= limit).then_some(end))
    }

    fn at(
        &mut self,
        mut at: usize,
        limit: usize,
        trailing_atoms: Option<usize>,
    ) -> Result<Option<(usize, Captures)>, String> {
        let mut captures: Captures = Default::default();
        for (index, part) in self.pattern.iter().enumerate() {
            let slot = match part {
                Part::Literal(tokens) => {
                    if !self.equal(at, limit, tokens)? {
                        return Ok(None);
                    }
                    at += tokens.len();
                    continue;
                }
                Part::ProtectedScript(slot) => {
                    let Some(end) = self.atom_end(at, limit)? else {
                        return Ok(None);
                    };
                    let tokens = &self.analysis.tokens;
                    let argument = match &tokens[at].kind {
                        Kind::Open if end > at + 2 => at + 1..end - 1,
                        // Never group just the name of an argument-taking
                        // command, for example the \frac in ^\frac12.
                        kind if matches!(kind, Kind::Character(c) if c.is_alphanumeric())
                            || matches!(kind, Kind::Word(word) if signature(word) == Some((0, false, true))) =>
                        {
                            captures.protected.push(at);
                            at..end
                        }
                        _ => return Ok(None),
                    };
                    if let Some(previous) = &captures.arguments[*slot] {
                        self.charge(argument.len())?;
                        if !tokens[previous.clone()]
                            .iter()
                            .map(|t| &t.kind)
                            .eq(tokens[argument.clone()].iter().map(|t| &t.kind))
                        {
                            return Ok(None);
                        }
                    } else {
                        captures.arguments[*slot] = Some(argument);
                    }
                    at = end;
                    continue;
                }
                Part::Capture(slot) => *slot,
            };
            let start = at;
            if let Some(previous) = &captures.arguments[slot] {
                let length = previous.len();
                if length > limit.saturating_sub(at) {
                    return Ok(None);
                }
                self.charge(length)?;
                let tokens = &self.analysis.tokens;
                if !tokens[previous.clone()]
                    .iter()
                    .zip(&tokens[at..at + length])
                    .all(|(left, right)| left.kind == right.kind)
                {
                    return Ok(None);
                }
                at += length;
                continue;
            }
            if index > 0
                && matches!(&self.pattern[index - 1],
                Part::Literal(tokens) if matches!(tokens.last(), Some(Kind::Character('^' | '_'))))
            {
                let Some(end) = self.atom_end(at, limit)? else {
                    return Ok(None);
                };
                at = end;
            } else if let Some(Part::Literal(following)) = self.pattern.get(index + 1) {
                loop {
                    let Some(end) = self.atom_end(at, limit)? else {
                        return Ok(None);
                    };
                    at = end;
                    if self.equal(at, limit, following)? {
                        break;
                    }
                }
            } else if let Some(atoms) = trailing_atoms {
                for _ in 0..atoms {
                    let Some(end) = self.atom_end(at, limit)? else {
                        return Ok(None);
                    };
                    at = end;
                }
            } else {
                while at < limit {
                    let Some(end) = self.atom_end(at, limit)? else {
                        return Ok(None);
                    };
                    at = end;
                }
            }
            if start == at {
                return Ok(None);
            }
            captures.arguments[slot] = Some(start..at);
        }
        Ok(Some((at, captures)))
    }
}

pub(crate) fn extract(
    source: &str,
    selection_bytes: Range<usize>,
    declaration: &str,
) -> Result<Plan, String> {
    let parsed = Declaration::parse(declaration)?;
    let name = parsed.definition.name.as_str();
    let analysis = Analysis::new(source)?;
    if signature(name).is_some()
        || document_command(name).is_some()
        || is_declared_command(&analysis, name)
        || analysis
            .tokens
            .iter()
            .any(|token| token.kind.word() == Some(name))
    {
        return Err("That command name is already used. Choose a new name.".into());
    }
    let sample = selection_tokens(source, &analysis, selection_bytes)?;
    let document = analysis.document.as_ref().expect("validated document");
    let first_body_import = analysis
        .imports
        .iter()
        .copied()
        .find(|&at| at > document.start);
    let pattern = pattern(&parsed)?;
    let mut matcher = Matcher {
        analysis: &analysis,
        pattern: &pattern,
        budget: MAX_TOKENS * 16,
    };
    // The default draft retains a following TeX space, but a parameterized
    // invocation ends in a brace and can preserve that space outside the call.
    let matches_sample = |matcher: &mut Matcher<'_>, end| {
        Ok::<_, String>(
            matcher
                .at(sample.start, end, None)?
                .filter(|(matched, _)| *matched == end),
        )
    };
    let (sample_end, sample_arguments) =
        if let Some(found) = matches_sample(&mut matcher, sample.end)? {
            found
        } else if analysis.tokens[sample.end - 1].kind == Kind::Space
            && let Some(found) = matches_sample(&mut matcher, sample.end - 1)?
        {
            found
        } else {
            return Err(
            "The command body must match the selected TeX. Use #1, #2, … for its variable parts."
                .into(),
        );
        };
    let trailing_atoms = if let Some(Part::Capture(slot)) = pattern.last()
        && let Some(range) = &sample_arguments.arguments[*slot]
    {
        let mut at = range.start;
        let mut count = 0;
        while at < range.end {
            at = matcher
                .atom_end(at, range.end)?
                .expect("sample was matched with balanced atoms");
            count += 1;
        }
        Some(count)
    } else {
        None
    };
    let delimiters = TexDelimiterIndex::new(source);
    let in_math = delimiters.math_at_caret(analysis.tokens[sample.start].bytes.start);
    let insertion = analysis.tokens[document.start].bytes.start;
    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let declaration = declaration
        .trim()
        .replace("\r\n", "\n")
        .replace('\n', newline);
    let declaration = format!("{declaration}%{newline}");
    let mut replacement = String::with_capacity(source.len());
    replacement.push_str(&source[..insertion]);
    replacement.push_str(&declaration);
    let mut expected = replacement.clone();
    let mut expected_at = insertion;
    let mut source_at = insertion;
    let mut at = document.start + 1;
    let mut occurrences = 0;
    let mut selection = None;
    while at < document.end {
        let (end, arguments) = if at == sample.start {
            (sample_end, sample_arguments.clone())
        } else if let Some(found) = matcher.at(at, document.end, trailing_atoms)? {
            found
        } else {
            at += 1;
            continue;
        };
        let start = analysis.tokens[at].bytes.start;
        let last = &analysis.tokens[end - 1];
        let mut bytes_end = last.bytes.end;
        let next = analysis.tokens.get(end);
        if parsed.definition.arguments != 0 {
            bytes_end = last.consumed_end;
        }
        let same_mode = delimiters.math_at_caret(start) == in_math
            && delimiters.math_at_caret(last.bytes.end.saturating_sub(1)) == in_math;
        let before_sample = at < sample.start && end > sample.start;
        let swallows_space =
            parsed.definition.arguments == 0 && next.is_some_and(|token| token.kind == Kind::Space);
        let blocked = before_sample
            || (!in_math && !arguments.protected.is_empty())
            || !same_mode
            || swallows_space
            || start < source_at
            || analysis.contains_comment(&(start..bytes_end))
            || check_expression(&analysis, &(at..end)).is_err()
            || first_body_import.is_some_and(|position| position < end);
        if blocked {
            if at == sample.start {
                return Err(
                    "This command would change the selected expression's context or whitespace."
                        .into(),
                );
            }
            at += 1;
            continue;
        }
        let mut invocation = format!("\\{name}");
        for at in arguments.protected {
            let bytes = &analysis.tokens[at].bytes;
            expected.push_str(&source[expected_at..bytes.start]);
            expected.push('{');
            expected.push_str(&source[bytes.clone()]);
            expected.push('}');
            expected_at = bytes.end;
        }
        for argument in &arguments.arguments[..parsed.definition.arguments] {
            let range = argument
                .as_ref()
                .expect("validated parameter has a bound capture");
            invocation.push('{');
            invocation.push_str(&render(&kinds(&analysis.tokens[range.clone()]))?);
            invocation.push('}');
        }
        if parsed.definition.arguments == 0
            && next.is_some_and(|token| token.bytes.start == bytes_end && token.kind.letter())
        {
            invocation.push(' ');
        }
        if replacement
            .len()
            .saturating_add(start - source_at)
            .saturating_add(invocation.len())
            > MAX_SOURCE_BYTES
        {
            return Err("The refactored document exceeds the 4 MiB size limit.".into());
        }
        replacement.push_str(&source[source_at..start]);
        let start = replacement.len();
        replacement.push_str(&invocation);
        if at == sample.start {
            selection = Some(start..replacement.len());
        }
        occurrences += 1;
        source_at = bytes_end;
        at = end;
    }
    let selection = selection.ok_or("The selection is no longer a direct TeX expression.")?;
    replacement.push_str(&source[source_at..]);
    // Verify the expansion of every new call at once. Comparing the TeX
    // tokens includes original grouping, script attachment, and word joins.
    let analyzed = Analysis::new(&replacement)?;
    let expanded = inline_with_analysis(
        &replacement,
        &analyzed,
        selection.start,
        InlineScope::AllOccurrences,
    )?;
    expected.push_str(&source[expected_at..]);
    if kinds(&lex(expanded.preview())?) != kinds(&lex(&expected)?) {
        return Err("Extraction would change the document's TeX tokens.".into());
    }
    Ok(Plan {
        original: source.into(),
        replacement,
        selection,
        label: format!("Extract \\{name}"),
        occurrences,
    })
}
