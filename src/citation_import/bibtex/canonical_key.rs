//! A bounded citation-key pattern over reviewed BibTeX metadata.
use super::{Entry, parse_entry, summary, validate_key};

pub(crate) const DEFAULT_KEY_PATTERN: &str = "camelcase names(1) year title(2)";

pub(crate) struct KeyPattern {
    style: Style,
    fields: Vec<Field>,
}

#[derive(Clone, Copy)]
enum Style {
    Camel,
    Pascal,
    Snake,
    Kebab,
}

enum Field {
    Names(usize),
    Initials(usize),
    Year,
    Title(usize),
    Journal(usize),
}

impl KeyPattern {
    pub(crate) const MAX_LENGTH: usize = 256;

    pub(crate) fn parse(pattern: &str) -> Result<Self, String> {
        if pattern.len() > Self::MAX_LENGTH || pattern.contains(['\n', '\r']) {
            return Err("Use a single citation key pattern of up to 256 characters.".into());
        }
        let mut words = pattern.split_whitespace();
        let style = match words.next() {
            Some("camelcase") => Style::Camel,
            Some("pascalcase") => Style::Pascal,
            Some("snakecase") => Style::Snake,
            Some("kebabcase") => Style::Kebab,
            _ => return Err("Start with camelcase, pascalcase, snakecase, or kebabcase.".into()),
        };
        let fields = words.map(Field::parse).collect::<Result<Vec<_>, _>>()?;
        if fields.is_empty() {
            return Err("Add at least one field such as names(1), year, or title(2).".into());
        }
        Ok(Self { style, fields })
    }

    pub(crate) fn generate(&self, source: &str) -> Result<String, String> {
        let entry = parse_entry(source)?;
        let mut key = String::new();
        for field in &self.fields {
            field.append(&entry, self.style, &mut key);
            if key.len() >= 128 {
                key.truncate(128);
                key.truncate(key.trim_end_matches(['_', '-']).len());
                break;
            }
        }
        if key.is_empty() {
            key = entry.key;
        }
        validate_key(&key)?;
        Ok(key)
    }
}

impl Field {
    fn parse(token: &str) -> Result<Self, String> {
        let invalid =
            || format!("Invalid field “{token}”. Use names, initials, year, title, or journal.");
        let (name, count) = if let Some((name, count)) = token.split_once('(') {
            let count = count
                .strip_suffix(')')
                .and_then(|value| value.parse::<usize>().ok())
                .filter(|count| (1..=20).contains(count))
                .ok_or_else(|| format!("Use a limit from 1 to 20 in “{token}”."))?;
            (name, Some(count))
        } else {
            (token, None)
        };
        Ok(match name {
            "names" => Self::Names(count.unwrap_or(1)),
            "initials" => Self::Initials(count.unwrap_or(1)),
            "year" if count.is_none() => Self::Year,
            "title" => Self::Title(count.unwrap_or(2)),
            "journal" => Self::Journal(count.unwrap_or(2)),
            _ => return Err(invalid()),
        })
    }

    fn append(&self, entry: &Entry, style: Style, key: &mut String) {
        let field = |name: &str| entry.fields.get(name).and_then(Option::as_deref);
        match *self {
            Self::Year => {
                if let Some(year) = summary::publication_year(entry) {
                    style.push(key, year);
                }
            }
            Self::Title(count) | Self::Journal(count) => {
                let value = if matches!(self, Self::Title(_)) {
                    field("title")
                } else {
                    field("journaltitle").or_else(|| field("journal"))
                };
                if let Some(ascii) = value.and_then(ascii_text) {
                    for word in words(&ascii).take(count) {
                        style.push(key, word);
                    }
                }
            }
            Self::Names(count) | Self::Initials(count) => {
                let initials = matches!(self, Self::Initials(_));
                if let Some(names) = summary::author_names(entry) {
                    for name in names
                        .filter(|name| !name.is_empty() && !name.eq_ignore_ascii_case("others"))
                        .take(count)
                    {
                        let Some((family, given)) = summary::name_parts(name) else {
                            continue;
                        };
                        if let Some(ascii) = ascii_text(if initials { given } else { family }) {
                            if initials {
                                let initials: String = words(&ascii)
                                    .filter_map(|word| word.chars().next())
                                    .collect();
                                style.push(key, &initials);
                            } else {
                                for word in words(&ascii) {
                                    style.push(key, word);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn ascii_text(value: &str) -> Option<String> {
    summary::plain_text(value, false).map(|text| deunicode::deunicode(&text))
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
}

impl Style {
    fn push(self, key: &mut String, word: &str) {
        let Some((initial, tail)) = word.split_at_checked(1) else {
            return;
        };
        let first = key.is_empty();
        if !first {
            match self {
                Self::Snake => key.push('_'),
                Self::Kebab => key.push('-'),
                _ => {}
            }
        }
        key.push(
            if matches!(self, Self::Pascal) || matches!(self, Self::Camel) && !first {
                (initial.as_bytes()[0] as char).to_ascii_uppercase()
            } else {
                (initial.as_bytes()[0] as char).to_ascii_lowercase()
            },
        );
        key.extend(tail.chars().map(|char| char.to_ascii_lowercase()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAPER: &str = r#"@article{PublisherKey,
        author = {García M{\'a}rquez, Jr., Gabriel José and Ludwig van Beethoven and {Research and Development Council} and others},
        date = {2026-12-01},
        title = {A {\emph{very useful}} $x$ result},
        journaltitle = {J. Comp. Physics},
    }"#;

    #[test]
    fn canonical_keys_use_author_order_limits_initials_and_biblatex_metadata() {
        for (pattern, expected) in [
            (DEFAULT_KEY_PATTERN, "garciaMarquez2026AVery"),
            (
                "pascalcase initials(2) names(3) year",
                "GjLGarciaMarquezVanBeethovenResearchAndDevelopmentCouncil2026",
            ),
            (
                "snakecase names(2) year title(3)",
                "garcia_marquez_van_beethoven_2026_a_very_useful",
            ),
            (
                "kebabcase names year journal(2)",
                "garcia-marquez-2026-j-comp",
            ),
        ] {
            assert_eq!(
                KeyPattern::parse(pattern).unwrap().generate(PAPER).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn absent_metadata_uses_the_reviewed_entry_key_and_long_keys_are_valid() {
        let pattern = KeyPattern::parse("snakecase names year").unwrap();
        assert_eq!(
            pattern
                .generate("@article{source-key, title={Title}}")
                .unwrap(),
            "source-key"
        );
        let pattern = KeyPattern::parse("kebabcase title").unwrap();
        let key = pattern
            .generate(&format!(
                "@article{{source, title={{a {} end}}}}",
                "x".repeat(200)
            ))
            .unwrap();
        assert_eq!(key.len(), 128);
        assert!(validate_key(&key).is_ok());
    }

    #[test]
    fn invalid_templates_report_the_operand_problem() {
        for bad in [
            "title(4)",
            "snakecase",
            "camelcase title(0)",
            "camelcase names(21)",
            "snakecase year(2)",
            "camelcase reference",
            "camelcase title(1)\nyear",
        ] {
            assert!(KeyPattern::parse(bad).is_err(), "{bad}");
        }
    }
}
