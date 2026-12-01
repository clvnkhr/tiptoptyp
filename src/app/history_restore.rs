use super::*;
use tiptoptyp_core::editor_history::History;

#[derive(Default)]
pub(super) enum State {
    #[default]
    Idle,
    Queued(Ticket),
    Reading {
        key: DocumentKey,
        job: LatestJob<Option<History<CCursorRange>>>,
    },
}

pub(super) struct Ticket {
    key: DocumentKey,
    path: PathBuf,
    fingerprint: u64,
    projection: Option<String>,
}

impl EditorApp {
    pub(super) fn queue_history_restore(&mut self) {
        let document = self.document();
        self.history_restore = match (document.path(), document.disk_fingerprint()) {
            (Some(path), Some(fingerprint)) if document.kind().is_editable() => {
                State::Queued(Ticket {
                    key: document.key(),
                    path: path.clone(),
                    fingerprint,
                    projection: document.config().map(|config| config.package.clone()),
                })
            }
            _ => State::Idle,
        };
    }

    pub(super) fn tick_history_restore(&mut self, context: &egui::Context) {
        let phase = std::mem::take(&mut self.history_restore);
        let current = self.document().key();
        self.history_restore = match phase {
            State::Queued(ticket) if ticket.key == current => {
                let key = ticket.key;
                let mut job = LatestJob::default();
                if job
                    .start_and_repaint("Load undo history", context, move || {
                        Ok(crate::editor_history::load(
                            ticket.path,
                            ticket.fingerprint,
                            ticket.projection,
                        ))
                    })
                    .is_ok()
                {
                    State::Reading { key, job }
                } else {
                    State::Idle
                }
            }
            State::Reading { key, mut job } if key == current => match job.poll() {
                LatestJobPoll::Pending => State::Reading { key, job },
                LatestJobPoll::Ready(Some(history)) => {
                    self.document_mut().restore_history(history);
                    State::Idle
                }
                _ => State::Idle,
            },
            _ => State::Idle,
        };
    }
}
