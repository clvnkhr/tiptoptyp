use super::*;
use crate::citation_import::bibtex;

#[derive(Default)]
pub(super) struct State {
    lint: Lint,
    pub(super) diagnostics: Vec<Diagnostic>,
}

#[derive(Default)]
enum Lint {
    #[default]
    Idle,
    Waiting {
        key: DocumentKey,
        until: Instant,
    },
    Running {
        key: DocumentKey,
        job: LatestJob<Vec<Diagnostic>>,
    },
    Complete(DocumentKey),
}

impl EditorApp {
    pub(super) fn is_bibliography(&self) -> bool {
        self.document().kind() == DocumentKind::Text
            && self
                .document()
                .path()
                .as_deref()
                .is_some_and(crate::document::is_bib_path)
    }

    pub(super) fn can_format_document(&self) -> bool {
        self.document().kind().typesetting_language().is_some() || self.is_bibliography()
    }

    pub(super) fn tick_bibliography(&mut self, context: &egui::Context) {
        let wanted = (self.is_bibliography() && self.settings.bibliography.lint)
            .then(|| self.document().key());
        let mut phase = std::mem::take(&mut self.bibliography.lint);
        if let Lint::Running { key, job } = &mut phase {
            match job.poll() {
                LatestJobPoll::Pending => {
                    self.bibliography.lint = phase;
                    return;
                }
                LatestJobPoll::Ready(diagnostics) if wanted == Some(*key) => {
                    self.bibliography.diagnostics = diagnostics;
                    self.update_tex_diagnostics();
                    phase = Lint::Complete(*key);
                }
                LatestJobPoll::Failed(error) if wanted == Some(*key) => {
                    self.show_file_error(error);
                    phase = Lint::Complete(*key);
                }
                _ => phase = Lint::Idle,
            }
        }
        let retained = match phase {
            Lint::Complete(key) => Some(key),
            _ => None,
        };
        if retained != wanted {
            self.clear_bibliography_diagnostics();
        }
        self.bibliography.lint = match (wanted, phase) {
            (None, _) => Lint::Idle,
            (Some(wanted), Lint::Complete(key)) if wanted == key => Lint::Complete(key),
            (Some(wanted), Lint::Waiting { key, until }) if wanted == key => {
                let remaining = until.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    let snapshot = self.document().snapshot();
                    let path = self
                        .document()
                        .path()
                        .clone()
                        .expect("bibliography has a filename");
                    let mut job = LatestJob::default();
                    match job.start_and_repaint("BibTeX diagnostics", context, move || {
                        let mut diagnostics = bibtex::lint_database(snapshot.source());
                        for diagnostic in &mut diagnostics {
                            diagnostic.source = DiagnosticSource::File(path.clone());
                        }
                        Ok(diagnostics)
                    }) {
                        Ok(()) => Lint::Running { key, job },
                        Err(error) => {
                            self.show_file_error(error.to_string());
                            Lint::Complete(key)
                        }
                    }
                } else {
                    context.request_repaint_after(remaining);
                    Lint::Waiting { key, until }
                }
            }
            (Some(key), _) => {
                let wait = Duration::from_millis(200);
                context.request_repaint_after(wait);
                Lint::Waiting {
                    key,
                    until: Instant::now() + wait,
                }
            }
        };
    }

    fn clear_bibliography_diagnostics(&mut self) {
        if !self.bibliography.diagnostics.is_empty() {
            self.bibliography.diagnostics.clear();
            self.update_tex_diagnostics();
        }
    }
}
