//! User-selected admission policy for single-outcome LanguageTool corrections.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Category {
    Spelling,
    Capitalization,
    Spacing,
    Punctuation,
    Grammar,
}

impl Category {
    pub(crate) const ALL: [Self; 5] = [
        Self::Spelling,
        Self::Capitalization,
        Self::Spacing,
        Self::Punctuation,
        Self::Grammar,
    ];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Spelling => "Spelling",
            Self::Capitalization => "Capitalization",
            Self::Spacing => "Spacing",
            Self::Punctuation => "Punctuation",
            Self::Grammar => "Grammar and wording",
        }
    }

    fn of(rule: Option<&str>, original: &str, replacement: &str) -> Self {
        let without_space = |ch: &char| !ch.is_whitespace();
        let letter_case = || {
            original
                .chars()
                .flat_map(char::to_lowercase)
                .eq(replacement.chars().flat_map(char::to_lowercase))
        };
        let only_spacing = || {
            original
                .chars()
                .filter(without_space)
                .eq(replacement.chars().filter(without_space))
        };
        let without_punctuation = |ch: &char| {
            !matches!(
                ch,
                '.' | ','
                    | ':'
                    | ';'
                    | '!'
                    | '?'
                    | '-'
                    | '‐'
                    | '‑'
                    | '–'
                    | '—'
                    | '\''
                    | '’'
                    | '‘'
                    | '"'
                    | '“'
                    | '”'
                    | '«'
                    | '»'
                    | '…'
                    | '('
                    | ')'
            )
        };
        if rule.is_some_and(|rule| is_spelling_rule(rule) || rule.starts_with("OXFORD_SPELLING")) {
            Self::Spelling
        } else if letter_case() {
            Self::Capitalization
        } else if only_spacing() {
            Self::Spacing
        } else if original
            .chars()
            .filter(without_punctuation)
            .eq(replacement.chars().filter(without_punctuation))
        {
            Self::Punctuation
        } else {
            Self::Grammar
        }
    }
}

pub(crate) fn is_spelling_rule(rule: &str) -> bool {
    ["MORFOLOGIK_RULE", "HUNSPELL_RULE", "SPELLER_RULE"]
        .iter()
        .any(|prefix| rule.starts_with(prefix))
}

pub(crate) const MAX_EXCLUSIONS_LENGTH: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Settings {
    pub(crate) categories: BTreeSet<Category>,
    pub(crate) excluded_rules: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            categories: Category::ALL.into(),
            excluded_rules: String::new(),
        }
    }
}

impl Settings {
    pub(crate) fn admits(&self, rule: Option<&str>, original: &str, replacement: &str) -> bool {
        if rule.is_some_and(|rule| {
            self.excluded_rules
                .split(|ch: char| ch == ',' || ch.is_whitespace())
                .any(|excluded| excluded.eq_ignore_ascii_case(rule))
        }) {
            return false;
        }
        self.categories
            .contains(&Category::of(rule, original, replacement))
    }

    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.excluded_rules.chars().count() > MAX_EXCLUSIONS_LENGTH {
            return Err("LTeX+ Autofix exclusions must be at most 4096 characters.".into());
        }
        if self.excluded_rules.contains('\0') {
            return Err("LTeX+ Autofix exclusions cannot contain null characters.".into());
        }
        Ok(())
    }

    pub(crate) fn apply_edits(&mut self, base: &Self, edited: &Self) {
        for category in Category::ALL {
            let enabled = edited.categories.contains(&category);
            if enabled != base.categories.contains(&category) {
                if enabled {
                    self.categories.insert(category);
                } else {
                    self.categories.remove(&category);
                }
            }
        }
        if edited.excluded_rules != base.excluded_rules {
            self.excluded_rules.clone_from(&edited.excluded_rules);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independently_filters_categories_and_exact_rule_codes() {
        let cases = [
            (Category::Spelling, "MORFOLOGIK_RULE_EN_GB", "teh", "the"),
            (
                Category::Capitalization,
                "UPPERCASE_SENTENCE_START",
                "über",
                "Über",
            ),
            (Category::Spacing, "WHITESPACE_RULE", "a  word", "a word"),
            (Category::Punctuation, "APOSTROPHE", "can't", "can’t"),
            (Category::Grammar, "PRP_VBP", "we has", "we have"),
        ];
        for (disabled, ..) in cases {
            let mut settings = Settings::default();
            settings.categories.remove(&disabled);
            for (category, rule, before, after) in cases {
                assert_eq!(
                    settings.admits(Some(rule), before, after),
                    disabled != category
                );
            }
        }
        let settings = Settings {
            excluded_rules: " PRP_VBP, SUBJECT_VERB_AGREEMENT\nAPOSTROPHE".into(),
            ..Default::default()
        };
        assert!(!settings.admits(Some("prp_vbp"), "we has", "we have"));
        assert!(settings.admits(Some("PRP_VBP_OTHER"), " we", "We"));
    }
}
