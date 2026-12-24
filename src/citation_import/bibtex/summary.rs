//! Author/year source hints for literal BibTeX data. No bibliography style is evaluated.
use super::Entry;
use std::{iter::Peekable, str::Chars, sync::Arc};
use unicode_normalization::UnicodeNormalization;

pub(super) fn of(entry: &Entry) -> Option<Arc<str>> {
    let year = publication_year(entry)?;
    let mut names = author_names(entry)?;
    let (family, _) = name_parts(names.next()?)?;
    let family = plain_family_name(family)?;
    let additional = if names.next().is_some() {
        " et al."
    } else {
        ""
    };
    Some(format!("{family}{additional}, {year}").into())
}

pub(super) fn publication_year(entry: &Entry) -> Option<&str> {
    let field = |key: &str| entry.fields.get(key).and_then(Option::as_deref);
    field("year")
        .map(str::trim)
        .filter(|year| literal_year(year))
        .or_else(|| field("date").and_then(date_year))
}

pub(super) fn author_names(entry: &Entry) -> Option<impl Iterator<Item = &str>> {
    let field = if entry.fields.contains_key("author") {
        "author"
    } else {
        "editor"
    };
    let names = entry.fields.get(field)?.as_deref()?;
    let separators = name_words(names)
        .filter(|&(_, word)| word.eq_ignore_ascii_case("and"))
        .map(|(at, word)| at..at + word.len())
        .chain(std::iter::once(names.len()..names.len()));
    let mut start = 0;
    Some(separators.map(move |separator| {
        let name = names[start..separator.start].trim();
        start = separator.end;
        name
    }))
}

fn literal_year(year: &str) -> bool {
    year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit())
}

fn date_year(date: &str) -> Option<&str> {
    let mut parts = date.trim().split('-');
    let year = parts.next().filter(|year| literal_year(year))?;
    for part in (&mut parts).take(2) {
        if part.len() != 2 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    }
    parts.next().is_none().then_some(year)
}

/// BibTeX supports "First von Last", "von Last, First", and
/// "von Last, Jr, First". Unbraced commas delimit the latter forms.
pub(super) fn name_parts(name: &str) -> Option<(&str, &str)> {
    let mut particle = None;
    let mut last = None;
    let mut words = name_words(name);
    while let Some((at, word)) = words.next() {
        if word == "," {
            let given_at = words
                .find(|&(_, word)| word == ",")
                .map_or(at + 1, |(at, _)| at + 1);
            return Some((name[..at].trim(), name[given_at..].trim()));
        }
        if particle.is_none() && starts_lowercase(word) {
            particle = Some(at);
        }
        last = Some(at..at + word.len());
    }
    let last = last?;
    let family_at = particle.unwrap_or(last.start);
    Some((&name[family_at..last.end], name[..family_at].trim()))
}

fn starts_lowercase(word: &str) -> bool {
    let first_letter = |text: &str| text.chars().find(|ch| ch.is_alphabetic());
    let first = if word.starts_with("{\\") {
        plain_family_name(word).and_then(|plain| first_letter(&plain))
    } else if word.starts_with('{') {
        None
    } else {
        first_letter(word)
    };
    first.is_some_and(char::is_lowercase)
}

/// Keep braced organizations and multiword surnames intact. An unbraced
/// `and` divides authors, and a comma introduces the given-name or suffix part.
fn name_words(source: &str) -> impl Iterator<Item = (usize, &str)> {
    let separator = |ch: char| ch.is_whitespace() || ch == '~';
    let mut chars = source.char_indices().peekable();
    std::iter::from_fn(move || {
        let (start, first) = chars.find(|(_, ch)| !separator(*ch))?;
        if first == ',' {
            return Some((start, &source[start..start + 1]));
        }
        let mut depth = usize::from(first == '{');
        let mut escaped = first == '\\';
        while let Some(&(at, ch)) = chars.peek() {
            if !escaped && depth == 0 && (separator(ch) || ch == ',') {
                return Some((start, &source[start..at]));
            }
            chars.next();
            if escaped {
                escaped = false;
            } else {
                match ch {
                    '{' => depth += 1,
                    '}' => depth = depth.saturating_sub(1),
                    '\\' => escaped = true,
                    _ => {}
                }
            }
        }
        Some((start, &source[start..]))
    })
}

fn plain_family_name(source: &str) -> Option<String> {
    plain_text(source, true)
}

pub(super) fn plain_text(source: &str, strict: bool) -> Option<String> {
    let mut output = String::new();
    let mut chars = source.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '{' | '}' => {}
            '~' => output.push(' '),
            '\\' => {
                if append_tex_name_command(&mut output, &mut chars).is_none() && strict {
                    return None;
                }
            }
            ch if ch.is_control() && !ch.is_whitespace() => return None,
            ch => output.push(ch),
        }
    }
    let plain = output.split_whitespace().collect::<Vec<_>>().join(" ");
    (!plain.is_empty()).then(|| plain.nfc().collect())
}

fn append_tex_name_command(output: &mut String, chars: &mut Peekable<Chars<'_>>) -> Option<()> {
    let first = chars.next()?;
    let mut command = first.to_string();
    if first.is_ascii_alphabetic() {
        while let Some(ch) = chars.next_if(char::is_ascii_alphabetic) {
            command.push(ch);
        }
        while chars.next_if(|ch| ch.is_whitespace()).is_some() {}
    }
    let literal = match command.as_str() {
        "aa" => 'å',
        "AA" => 'Å',
        "ae" => 'æ',
        "AE" => 'Æ',
        "oe" => 'œ',
        "OE" => 'Œ',
        "o" => 'ø',
        "O" => 'Ø',
        "l" => 'ł',
        "L" => 'Ł',
        "ss" => 'ß',
        "i" => 'ı',
        "j" => 'ȷ',
        "&" => '&',
        " " => ' ',
        name => {
            let accent = match name {
                "`" => '\u{300}',
                "'" => '\u{301}',
                "^" => '\u{302}',
                "~" => '\u{303}',
                "=" => '\u{304}',
                "u" => '\u{306}',
                "." => '\u{307}',
                "\"" => '\u{308}',
                "r" => '\u{30a}',
                "H" => '\u{30b}',
                "v" => '\u{30c}',
                "d" => '\u{323}',
                "c" => '\u{327}',
                "k" => '\u{328}',
                "b" => '\u{331}',
                _ => return None,
            };
            let braced = chars.next_if_eq(&'{').is_some();
            let base = match chars.next()? {
                '\\' => match chars.next()? {
                    letter @ ('i' | 'j') => letter,
                    _ => return None,
                },
                letter if letter.is_alphabetic() => letter,
                _ => return None,
            };
            if braced && chars.next_if_eq(&'}').is_none() {
                return None;
            }
            output.extend([base, accent]);
            return Some(());
        }
    };
    output.push(literal);
    Some(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn bibtex_summaries_preserve_particles_compound_names_and_accents() {
        let source = r#"
@article{evans, author={Lawrence C. Evans}, year=2010}
@article{hansen, author={Brinch Hansen, Per and Lee, Han}, date={2020-03-11}}
@article{mixed, author={{École and Institute} AnD Louis Dupont AND 陈 明}, year=2024}
@article{poussin, author={Charles de la Vall{\'e}e Poussin}, year=1899}
@misc{corp, author={{Research and Development Council}}, year={2022}}
@misc{editor, editor={Smith, Jr., John and others}, year=2026}
@article{unknown, author={\unexpanded}, year=2021}
@article{undated, author={Some Person}, date={n.d.}}
"#;
        let entries: std::collections::HashMap<_, _> = super::super::citation_summaries(source)
            .unwrap()
            .map(|(key, _, value)| (key, value))
            .collect();
        for (key, expected) in [
            ("evans", Some("Evans, 2010")),
            ("hansen", Some("Brinch Hansen et al., 2020")),
            ("mixed", Some("École and Institute et al., 2024")),
            ("poussin", Some("de la Vallée Poussin, 1899")),
            ("corp", Some("Research and Development Council, 2022")),
            ("editor", Some("Smith et al., 2026")),
            ("unknown", None),
            ("undated", None),
        ] {
            assert_eq!(entries[key].as_deref(), expected, "{key}");
        }
    }
}
