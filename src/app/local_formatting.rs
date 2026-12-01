//! Format requests fulfilled by a finite local worker instead of an LSP.
use super::*;
use crate::citation_import::bibtex::{self, EditorSettings};

#[derive(Clone)]
enum Work {
    Bibliography(EditorSettings),
    TexCode {
        caret: usize,
        kind: DocumentKind,
        root: PathBuf,
        tool: crate::toolchain::ToolResolution,
    },
}

pub(super) struct Request {
    key: DocumentKey,
    token: u64,
    work: Work,
}

#[derive(Default)]
pub(super) enum State {
    #[default]
    Idle,
    Queued(Request),
    Running {
        request: Request,
        job: LatestJob<Vec<LspTextEdit>>,
    },
}

impl EditorApp {
    pub(super) fn queue_bibliography_format(&mut self, intent: formatting::Intent) {
        self.queue_local_format(intent, Work::Bibliography(self.settings.bibliography));
    }

    pub(super) fn request_tex_code_block_format(&mut self, context: &egui::Context) {
        if self.source_edit_blocked() || self.document().kind().typesetting_language().is_none() {
            return;
        }
        if !self.tex_tools.tex_fmt.is_available() {
            self.show_file_error(
                "Install tex-fmt in Settings → Tools to format TeX code blocks".into(),
            );
            return;
        }
        let caret = self.editor_snapshot(context).cursor.primary.index.0;
        self.queue_local_format(
            formatting::Intent::Edit,
            Work::TexCode {
                caret,
                kind: self.document().kind(),
                root: self.project_root(),
                tool: self.tex_tools.tex_fmt.clone(),
            },
        );
    }

    fn queue_local_format(&mut self, intent: formatting::Intent, work: Work) {
        let key = self.document().key();
        self.activity.format_error = None;
        self.local_formatting = State::Queued(Request {
            key,
            token: self.formatting.request(key, intent),
            work,
        });
    }

    pub(super) fn tick_local_formatting(&mut self, context: &egui::Context) {
        let phase = std::mem::take(&mut self.local_formatting);
        let request = match &phase {
            State::Idle => return,
            State::Queued(request) | State::Running { request, .. } => request,
        };
        if self.formatting.request_key_for(request.token) != Some(request.key) {
            return;
        }
        let configured = match &request.work {
            Work::Bibliography(settings) => {
                self.settings.bibliography == *settings && self.is_bibliography()
            }
            Work::TexCode { kind, tool, .. } => {
                *kind == self.document().kind() && *tool == self.tex_tools.tex_fmt
            }
        };
        if self.document().key() != request.key || !configured || self.source_edit_blocked() {
            self.formatting.complete(request.key, request.token);
            return;
        }
        match phase {
            State::Idle => unreachable!(),
            State::Queued(request) => {
                let source = self.document().snapshot();
                let work = request.work.clone();
                let mut job = LatestJob::default();
                match job.start_and_repaint("Format source", context, move || {
                    let source = source.source();
                    let formatted = match work {
                        Work::Bibliography(settings) => bibtex::format_database(source, settings)?,
                        Work::TexCode {
                            caret,
                            kind,
                            root,
                            tool,
                        } => {
                            let byte = source
                                .char_indices()
                                .nth(caret)
                                .map_or(source.len(), |(at, _)| at);
                            let block = crate::tex_code_block::at(source, byte, kind).ok_or(
                                "Place the caret inside a code block tagged TeX or LaTeX.",
                            )?;
                            block.format(source, &root, &tool)?
                        }
                    };
                    Ok(crate::tex::minimal_edits(source, &formatted))
                }) {
                    Ok(()) => self.local_formatting = State::Running { request, job },
                    Err(error) => self.finish_formatting_failure(
                        request.key,
                        request.token,
                        error.to_string(),
                    ),
                }
            }
            State::Running { request, mut job } => match job.poll() {
                LatestJobPoll::Ready(edits) => {
                    let intent = self
                        .formatting
                        .complete(request.key, request.token)
                        .expect("admitted local format");
                    self.apply_formatted_document(context, intent, &edits);
                }
                LatestJobPoll::Failed(error) => {
                    self.finish_formatting_failure(request.key, request.token, error)
                }
                LatestJobPoll::Pending => self.local_formatting = State::Running { request, job },
                LatestJobPoll::Idle => unreachable!("format owns its worker"),
            },
        }
    }
}
