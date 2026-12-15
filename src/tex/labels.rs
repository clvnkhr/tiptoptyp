//! Literal LaTeX label kinds, editable prefixes, and compiler-assigned values.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

macro_rules! label_kinds {
    ($($kind:ident, $title:literal, $prefix:literal;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub(crate) enum Kind {
            $($kind,)+
        }

        impl Kind {
            pub(crate) const ALL: &[Self] = &[$(Self::$kind,)+];

            pub(crate) const fn title(self) -> &'static str {
                match self {
                    $(Self::$kind => $title,)+
                }
            }

            const fn default_prefix(self) -> &'static str {
                match self {
                    $(Self::$kind => $prefix,)+
                }
            }
        }
    };
}

label_kinds! {
    Part, "Part", "part:";
    Chapter, "Chapter", "chap:";
    Section, "Section", "sec:";
    Subsection, "Subsection", "ssec:";
    Subsubsection, "Subsubsection", "sssec:";
    Paragraph, "Paragraph", "par:";
    Subparagraph, "Subparagraph", "spar:";
    Theorem, "Theorem", "thm:";
    Lemma, "Lemma", "lem:";
    Definition, "Definition", "def:";
    Corollary, "Corollary", "cor:";
    Proposition, "Proposition", "prop:";
    Remark, "Remark", "rem:";
    Example, "Example", "ex:";
    Exercise, "Exercise", "exer:";
    Assumption, "Assumption", "ass:";
    Claim, "Claim", "clm:";
    Conjecture, "Conjecture", "conj:";
    Figure, "Figure", "fig:";
    Table, "Table", "tab:";
    Equation, "Equation", "eq:";
}

impl Kind {
    pub(crate) fn heading(command: &str) -> Option<Self> {
        Some(match command {
            "part" => Self::Part,
            "chapter" => Self::Chapter,
            "section" => Self::Section,
            "subsection" => Self::Subsection,
            "subsubsection" => Self::Subsubsection,
            "paragraph" => Self::Paragraph,
            "subparagraph" => Self::Subparagraph,
            _ => return None,
        })
    }

    pub(crate) fn named(title: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|kind| kind.title().eq_ignore_ascii_case(title))
    }

    pub(crate) fn environment(name: &str) -> Option<Self> {
        Some(match name {
            "thm" => Self::Theorem,
            "lem" => Self::Lemma,
            "defn" | "dfn" => Self::Definition,
            "cor" => Self::Corollary,
            "prop" => Self::Proposition,
            "rem" => Self::Remark,
            "ex" => Self::Example,
            "fig" | "figure*" => Self::Figure,
            "tab" | "table*" => Self::Table,
            "align" | "alignat" | "eqnarray" | "flalign" | "gather" | "multline" => Self::Equation,
            _ => Self::named(name).filter(|kind| Self::heading(name) != Some(*kind))?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Prefixes(BTreeMap<Kind, String>);

impl Default for Prefixes {
    fn default() -> Self {
        Self(
            Kind::ALL
                .iter()
                .map(|&kind| (kind, kind.default_prefix().to_owned()))
                .collect(),
        )
    }
}

impl Prefixes {
    pub(crate) fn get(&self, kind: Kind) -> &str {
        self.0
            .get(&kind)
            .map_or(kind.default_prefix(), String::as_str)
    }

    pub(crate) fn get_mut(&mut self, kind: Kind) -> &mut String {
        self.0
            .entry(kind)
            .or_insert_with(|| kind.default_prefix().to_owned())
    }

    pub(crate) fn apply_edits(&mut self, base: &Self, edited: &Self) {
        for &kind in Kind::ALL {
            if edited.get(kind) != base.get(kind) {
                *self.get_mut(kind) = edited.get(kind).to_owned();
            }
        }
    }

    pub(crate) fn validate(&self) -> Result<(), String> {
        for (kind, value) in &self.0 {
            if value.len() > 32
                || !value.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'-' | b'_' | b'.')
                })
            {
                return Err(format!(
                    "The {} label prefix can contain up to 32 ASCII letters, digits, or : - _ .",
                    kind.title()
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn classify(&self, key: &str) -> Option<Kind> {
        let mut matches = Kind::ALL.iter().copied().filter(|&kind| {
            let prefix = self.get(kind);
            !prefix.is_empty() && key.starts_with(prefix)
        });
        let kind = matches.next()?;
        matches.next().is_none().then_some(kind)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct AuxLabel<'a> {
    anchor: Option<&'a str>,
    number: Option<&'a str>,
    kind: Option<Kind>,
    manual_tag: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CompiledLabel {
    pub(crate) anchor: Option<String>,
    pub(crate) number: String,
    pub(crate) kind: Option<Kind>,
    manual_tag: bool,
}

#[derive(Debug, Default)]
pub(crate) struct CompiledLabels {
    // A repeated key is ambiguous even when a compiler proceeded with one value.
    values: BTreeMap<String, Option<CompiledLabel>>,
    mathtools_references: BTreeSet<String>,
}

impl CompiledLabels {
    pub(crate) fn record(&mut self, key: &str, label: AuxLabel<'_>) {
        self.values
            .entry(key.to_owned())
            .and_modify(|old| *old = None)
            .or_insert_with(|| {
                label.number.map(|number| CompiledLabel {
                    number: number.into(),
                    anchor: label.anchor.map(str::to_owned),
                    kind: label.kind,
                    manual_tag: label.manual_tag,
                })
            });
    }

    pub(crate) fn record_mathtools_reference(&mut self, key: &str) {
        self.mathtools_references.insert(key.into());
    }

    pub(crate) fn get(&self, key: &str) -> Option<&CompiledLabel> {
        self.values.get(key)?.as_ref()
    }

    pub(crate) fn displayed(
        &self,
        key: &str,
        source_kind: Option<Kind>,
        mathtools: MathtoolsOptions,
    ) -> Option<&CompiledLabel> {
        let label = self.get(key)?;
        // An equation that mathtools hides can still write a newlabel record
        // containing an inherited section or equation number. The package's
        // own reference marker proves that the label was selected for display.
        let hidden = mathtools.only_references == Switch::On
            && source_kind.or(label.kind) == Some(Kind::Equation)
            && !self.mathtools_references.contains(key)
            && !(label.manual_tag
                && matches!(mathtools.manual_tags, Switch::On | Switch::Ambiguous));
        (!hidden).then_some(label)
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = &str> {
        self.values.keys().map(String::as_str)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

pub(crate) enum AuxRecord<'a> {
    Label(&'a str, AuxLabel<'a>),
    MathtoolsReference(&'a str),
    Input(&'a str),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Switch {
    #[default]
    Unspecified,
    On,
    Off,
    Ambiguous,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct MathtoolsOptions {
    only_references: Switch,
    manual_tags: Switch,
}

impl MathtoolsOptions {
    pub(crate) fn observe(&mut self, options: &str) {
        for option in options.split(',') {
            let (name, value) = option.split_once('=').unwrap_or((option, "true"));
            let switch = match name.trim() {
                "showonlyrefs" => &mut self.only_references,
                "showmanualtags" => &mut self.manual_tags,
                _ => continue,
            };
            let value = value.trim();
            let value = group(value)
                .filter(|(_, rest)| rest.trim().is_empty())
                .map_or(value, |(body, _)| body.trim());
            let value = match value {
                "true" => Switch::On,
                "false" => Switch::Off,
                _ => Switch::Ambiguous,
            };
            *switch = match *switch {
                Switch::Unspecified => value,
                known if known == value => known,
                _ => Switch::Ambiguous,
            };
        }
    }
}

fn group(source: &str) -> Option<(&str, &str)> {
    let source = source.trim_start().strip_prefix('{')?;
    let mut depth = 1;
    let mut escaped = false;
    for (index, ch) in source.char_indices() {
        if std::mem::take(&mut escaped) {
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&source[..index], &source[index + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

pub(crate) fn literal_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 512
        && key.chars().all(|ch| {
            !ch.is_whitespace() && !ch.is_control() && !"\\{}[]#$%~^,&\u{fffd}".contains(ch)
        })
}

/// Read literal aux data only. TeX macros and formatted number values stay opaque.
pub(crate) fn aux_record(line: &str) -> Option<AuxRecord<'_>> {
    if let Some(rest) = line.strip_prefix(r"\@input") {
        let (path, _) = group(rest)?;
        return Some(AuxRecord::Input(path));
    }
    if let Some(rest) = line.strip_prefix(r"\MT@newlabel") {
        let (key, rest) = group(rest)?;
        return (literal_key(key) && rest.trim().is_empty())
            .then_some(AuxRecord::MathtoolsReference(key));
    }
    let (key, fields) = group(line.strip_prefix(r"\newlabel")?)?;
    if !literal_key(key) || key.ends_with("@cref") {
        return None;
    }
    let (fields, _) = group(fields)?;
    let (number, rest) = group(fields)?;
    let number = number.trim().trim_end_matches(r"\relax").trim_end();
    // AMS writes a literal manual tag as a nested group (for example {{P}}).
    let manual = group(number).filter(|(_, rest)| rest.trim().is_empty());
    let number = manual.map_or(number, |(number, _)| number.trim());
    let number = (!number.is_empty()
        && number.len() <= 128
        && !number
            .chars()
            .any(|ch| ch.is_control() || "{}\\%\u{fffd}".contains(ch)))
    .then_some(number);
    let anchor = group(rest)
        .and_then(|(_, rest)| group(rest))
        .and_then(|(_, rest)| group(rest))
        .map(|(anchor, _)| anchor)
        .filter(|anchor| !anchor.is_empty() && anchor.len() <= 512);
    let kind = anchor
        .and_then(|anchor| anchor.split_once('.'))
        .and_then(|(name, _)| Kind::heading(name).or_else(|| Kind::environment(name)));
    Some(AuxRecord::Label(
        key,
        AuxLabel {
            anchor,
            number,
            kind,
            manual_tag: manual.is_some(),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiler_values_keep_real_numbers_and_ignore_companion_cleveref_records() {
        let mut labels = CompiledLabels::default();
        for line in [
            r"\newlabel{thm:point}{{A.3}{12}{A {nested} name}{theorem.3}{}}",
            r"\newlabel{thm:point@cref}{{[theorem][3][1]A.3}{[1][12][]12}}",
            r"\newlabel{eq:energy}{{8}{2}}",
            r"\newlabel{unnumbered}{{}{1}}",
            r"\newlabel{macro}{{\mycounter}{1}}",
        ] {
            if let Some(AuxRecord::Label(key, label)) = aux_record(line) {
                labels.record(key, label);
            }
        }
        assert_eq!(labels.get("thm:point").unwrap().number, "A.3");
        assert_eq!(labels.get("thm:point").unwrap().kind, Some(Kind::Theorem));
        assert_eq!(labels.get("eq:energy").unwrap().number, "8");
        assert!(labels.get("thm:point@cref").is_none());
        assert!(labels.get("unnumbered").is_none());
        assert!(labels.get("macro").is_none());
        let (key, label) = match aux_record(r"\newlabel{thm:point}{{4}{3}}").unwrap() {
            AuxRecord::Label(key, label) => (key, label),
            _ => panic!("expected a label"),
        };
        labels.record(key, label);
        assert!(labels.get("thm:point").is_none());
    }

    #[test]
    fn showonlyrefs_excludes_inherited_values_without_claiming_non_equation_labels() {
        let mut labels = CompiledLabels::default();
        for line in [
            r"\newlabel{custom-unused}{{1}{1}{Reference test}{section.1}{}}",
            r"\newlabel{plain-ref}{{1}{1}{Reference test}{equation.1.1}{}}",
            r"\newlabel{equation-used}{{1.1}{1}{Reference test}{equation.1.1}{}}",
            r"\newlabel{theorem-unused}{{1.1}{1}{}{theorem.1.1}{}}",
            r"\newlabel{manual-unused}{{{P}}{1}{}{equation.1.1}{}}",
            r"\MT@newlabel{equation-used}",
        ] {
            match aux_record(line).unwrap() {
                AuxRecord::Label(key, label) => labels.record(key, label),
                AuxRecord::MathtoolsReference(key) => labels.record_mathtools_reference(key),
                AuxRecord::Input(_) => unreachable!(),
            }
        }
        let mut options = MathtoolsOptions::default();
        assert!(
            labels
                .displayed("custom-unused", Some(Kind::Equation), options)
                .is_some()
        );
        options.observe("showonlyrefs = {true}");
        for key in ["custom-unused", "plain-ref", "manual-unused"] {
            assert!(
                labels
                    .displayed(key, Some(Kind::Equation), options)
                    .is_none()
            );
        }
        assert_eq!(
            labels
                .displayed("equation-used", Some(Kind::Equation), options)
                .unwrap()
                .number,
            "1.1"
        );
        assert!(
            labels
                .displayed("theorem-unused", Some(Kind::Theorem), options)
                .is_some()
        );
        options.observe("showmanualtags");
        assert_eq!(
            labels
                .displayed("manual-unused", Some(Kind::Equation), options)
                .unwrap()
                .number,
            "P"
        );
        assert!(
            labels.keys().any(|key| key == "custom-unused"),
            "hidden keys remain reserved"
        );
    }
}
