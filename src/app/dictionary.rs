//! Current spelling findings and atomic additions to the personal dictionary.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;

use super::*;

pub(super) fn is_standalone_word(source: &str, bytes: Range<usize>) -> bool {
    let part_of_word = |character: char| character.is_alphanumeric() || character == '_';
    !source[..bytes.start]
        .chars()
        .next_back()
        .is_some_and(part_of_word)
        && !source[bytes.end..].chars().next().is_some_and(part_of_word)
}

pub(super) fn append_words<'a>(
    dictionary: &mut String,
    words: impl IntoIterator<Item = &'a str>,
) -> Result<bool, String> {
    crate::writing::validate_dictionary(dictionary)?;
    let mut seen: HashSet<_> = dictionary.lines().map(str::trim).collect();
    let additions: Vec<_> = words.into_iter().filter(|word| seen.insert(word)).collect();
    if additions.is_empty() {
        return Ok(false);
    }
    let mut updated = dictionary.clone();
    for word in additions {
        if !updated.is_empty() && !updated.ends_with('\n') {
            updated.push('\n');
        }
        updated.push_str(word);
    }
    crate::writing::validate_dictionary(&updated)?;
    *dictionary = updated;
    Ok(true)
}

#[derive(Default)]
pub(super) struct Selection {
    checked: BTreeSet<String>,
    error: Option<String>,
}

impl Selection {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        dictionary: &mut String,
        words: &[String],
    ) -> bool {
        if ui.available_width() >= 440.0 {
            ui.columns_const(|[input, checklist]| {
                let valid = show_input(input, dictionary);
                self.show_list(checklist, dictionary, words, valid);
                valid
            })
        } else {
            let valid = show_input(ui, dictionary);
            self.show_list(ui, dictionary, words, valid);
            valid
        }
    }

    fn show_list(
        &mut self,
        ui: &mut egui::Ui,
        dictionary: &mut String,
        words: &[String],
        valid: bool,
    ) {
        let existing: HashSet<_> = dictionary.lines().map(str::trim).collect();
        let candidates: Vec<_> = words
            .iter()
            .map(String::as_str)
            .filter(|word| !existing.contains(word))
            .collect();
        self.checked
            .retain(|word| candidates.binary_search(&word.as_str()).is_ok());
        let add = ui.add_enabled(
            valid && !self.checked.is_empty(),
            egui::Button::new("Add selected to dictionary"),
        );
        #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
        crate::desktop_test::observe("settings.dictionary.add", &add);
        if add.clicked() {
            match append_words(dictionary, self.checked.iter().map(String::as_str)) {
                Ok(_) => {
                    self.checked.clear();
                    self.error = None;
                }
                Err(error) => self.error = Some(error),
            }
        }
        if candidates.is_empty() {
            ui.weak("No spelling words reported");
            self.error = None;
        }
        let row_height = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical()
            .id_salt("reported-spelling-words")
            .max_height(140.0)
            .show_rows(ui, row_height, candidates.len(), |ui, rows| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                for index in rows {
                    let word = candidates[index];
                    let mut checked = self.checked.contains(word);
                    let checkbox = ui.checkbox(&mut checked, word);
                    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
                    crate::desktop_test::observe(
                        &format!("settings.dictionary.word.{index}"),
                        &checkbox,
                    );
                    if checkbox.changed() {
                        if checked {
                            self.checked.insert(word.to_owned());
                        } else {
                            self.checked.remove(word);
                        }
                        self.error = None;
                    }
                }
            });
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }
}

fn show_input(ui: &mut egui::Ui, dictionary: &mut String) -> bool {
    let label = ui.label(RichText::new(SettingsTarget::HarperDictionary.label()).strong());
    ui.label(RichText::new("One word per line. Used by LTeX+ and Harper.").weak());
    let _response = egui::ScrollArea::vertical()
        .id_salt("harper-personal-dictionary-scroll")
        .max_height(140.0)
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(dictionary)
                    .id_salt("harper-personal-dictionary")
                    .font(egui::TextStyle::Monospace)
                    .desired_width(f32::INFINITY)
                    .desired_rows(6)
                    .char_limit(65_536)
                    .hint_text("One word per line"),
            )
            .labelled_by(label.id)
        })
        .inner;
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe("settings.harper.dictionary", &_response);
    match crate::writing::validate_dictionary(dictionary) {
        Ok(()) => true,
        Err(error) => {
            ui.colored_label(ui.visuals().error_fg_color, error);
            false
        }
    }
}

impl EditorApp {
    pub(crate) fn spelling_revision(&self) -> Option<(DocumentKey, u64, u64)> {
        (!self.tabs.is_empty() && self.lifecycle.allows_document_work())
            .then(|| self.diagnostic_presentation())
    }

    pub(crate) fn collect_spelling_words(&self, words: &mut BTreeSet<String>) {
        let Some((key, _, _)) = self.spelling_revision() else {
            return;
        };
        let mut ownership = HashMap::new();
        let mut candidates: Vec<_> = self
            .preview
            .editor_diagnostics
            .iter()
            .filter_map(|diagnostic| {
                let word = super::diagnostic_corrections::dictionary_word(diagnostic)?;
                let correction = diagnostic.correction.as_ref()?;
                if !correction.is_current(key)
                    || self
                        .diagnostic_regions
                        .suppresses_range(self.tabs.active_id(), &correction.range)
                    || !*ownership
                        .entry(&diagnostic.source)
                        .or_insert_with(|| self.diagnostic_targets_current_document(diagnostic))
                {
                    return None;
                }
                Some((correction.range.clone(), word))
            })
            .collect();
        candidates.sort_unstable_by_key(|(range, _)| range.start);

        // Validate all findings against the source in one sweep. Settings can
        // read a parked editor without recreating its per-character index.
        let source = self.document().source();
        let mut offsets = source
            .char_indices()
            .map(|(offset, _)| offset)
            .enumerate()
            .peekable();
        for (range, word) in candidates {
            while offsets
                .peek()
                .is_some_and(|(scalar, _)| *scalar < range.start)
            {
                offsets.next();
            }
            let Some(&(scalar, start)) = offsets.peek() else {
                break;
            };
            if scalar != range.start || range.len() != word.chars().count() {
                continue;
            }
            let end = start + word.len();
            if source.get(start..end) == Some(word) && is_standalone_word(source, start..end) {
                words.insert(word.to_owned());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spelling_candidates_use_current_unsuppressed_complete_words_from_both_providers() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        app.lifecycle = DocumentLifecycle::Active;
        let source = "Évariste Riesz Rieszfoo Grammatical Stale\n//diag:off\nHidden\n//diag:on";
        app.document_mut().replace_unprojected_untitled(source);
        let key = app.document().key();
        let diagnostic = |provider: &str, rule: &str, word: &str, start: usize, revision| {
            let mut correction = crate::diagnostics::DiagnosticCorrection::new(
                start..start + word.chars().count(),
                word.into(),
                Some(rule.into()),
                Some("Spelling".into()),
                Vec::new(),
            );
            correction.document = Some(revision);
            Diagnostic {
                source: DiagnosticSource::Main,
                provider: Some(provider.into()),
                severity: DiagnosticSeverity::Warning,
                message: "Check spelling".into(),
                location: None,
                details: Vec::new(),
                correction: Some(correction),
            }
        };
        app.preview.editor_diagnostics = vec![
            diagnostic("LTeX+", "MORFOLOGIK_RULE_EN_GB", "Évariste", 0, key),
            diagnostic("Harper", "SpellCheck", "Riesz", 9, key),
            diagnostic("LTeX+", "MORFOLOGIK_RULE_EN_GB", "Riesz", 9, key),
            diagnostic("Harper", "SpellCheck", "Riesz", 15, key),
            diagnostic("Harper", "Grammar", "Grammatical", 24, key),
            diagnostic("Harper", "SpellCheck", "Stale", 36, key.after_edit()),
            diagnostic(
                "Harper",
                "SpellCheck",
                "Hidden",
                source.split_once("Hidden").unwrap().0.chars().count(),
                key,
            ),
        ];
        app.mark_diagnostics_changed();
        app.prepare_diagnostic_visibility(None);

        let mut candidates = BTreeSet::new();
        app.collect_spelling_words(&mut candidates);
        assert_eq!(
            candidates,
            BTreeSet::from(["Riesz".to_owned(), "Évariste".to_owned()])
        );
    }

    #[test]
    fn batch_addition_preserves_existing_text_and_is_atomic_at_the_limit() {
        let mut dictionary = "    Évariste\n".to_owned();
        assert!(append_words(&mut dictionary, ["Évariste", "Riesz", "Leray", "Riesz"]).unwrap());
        assert_eq!(dictionary, "    Évariste\nRiesz\nLeray");
        assert!(!append_words(&mut dictionary, ["Leray"]).unwrap());

        let original = "a\n".repeat(32 * 1024);
        let mut dictionary = original.clone();
        assert!(append_words(&mut dictionary, ["Leray", "Riesz"]).is_err());
        assert_eq!(dictionary, original);
    }
}
