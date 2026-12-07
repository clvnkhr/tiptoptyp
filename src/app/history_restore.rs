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
        queued: Option<Ticket>,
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
        let ticket = match (document.path(), document.disk_fingerprint()) {
            (Some(path), Some(fingerprint)) if document.kind().is_editable() => Some(Ticket {
                key: document.key(),
                path: path.clone(),
                fingerprint,
                projection: document.config().map(|config| config.package.clone()),
            }),
            _ => None,
        };
        if let State::Reading { queued, .. } = &mut self.history_restore {
            *queued = ticket;
        } else {
            self.history_restore = ticket.map_or(State::Idle, State::Queued);
        }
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
                    State::Reading {
                        key,
                        job,
                        queued: None,
                    }
                } else {
                    State::Idle
                }
            }
            State::Reading {
                key,
                mut job,
                queued,
            } => match job.poll() {
                LatestJobPoll::Pending => State::Reading { key, job, queued },
                result => {
                    if let LatestJobPoll::Ready(Some(history)) = result
                        && key == current
                        && self.document_mut().restore_history(history)
                    {
                        self.invalidate_parked_panes();
                    }
                    let next = queued.filter(|ticket| ticket.key == current && ticket.key != key);
                    if next.is_some() {
                        context.request_repaint();
                    }
                    next.map_or(State::Idle, State::Queued)
                }
            },
            _ => State::Idle,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_reader_keeps_only_the_latest_waiting_document() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        let open = |app: &mut EditorApp, name: &str| {
            let source = "current";
            app.document_mut().replace_loaded_unprojected(
                source.into(),
                directory.path().join(name),
                DocumentKind::Tex,
                Some(tiptoptyp::save_transaction::fingerprint(source.as_bytes())),
            );
        };
        open(&mut app, "first.tex");
        let key = app.document().key();
        let mut old = crate::document::DocumentSession::new(key.owner, "old", DocumentKind::Tex);
        old.edit(CCursorRange::default(), |source| *source = "current".into());
        let history = old.history_checkpoint().unwrap();
        let (release, reader) = std::sync::mpsc::channel();
        let mut job = LatestJob::default();
        job.start("gated undo archive", move || {
            reader.recv().map_err(|error| error.to_string())?;
            Ok(Some(history))
        })
        .unwrap();
        app.history_restore = State::Reading {
            key,
            job,
            queued: None,
        };

        for name in ["second.tex", "latest.tex"] {
            open(&mut app, name);
            app.queue_history_restore();
            app.tick_history_restore(&context);
            assert!(matches!(
                &app.history_restore,
                State::Reading { key: running, queued: Some(ticket), .. }
                    if *running == key && ticket.path.ends_with(name)
            ));
        }

        release.send(()).unwrap();
        let State::Reading { job, .. } = &mut app.history_restore else {
            panic!("the original worker must still be owned");
        };
        job.wait_until_ready_for_test().unwrap();
        app.tick_history_restore(&context);
        assert_eq!(app.document().history_entries().count(), 0);
        assert!(matches!(
            &app.history_restore,
            State::Queued(ticket) if ticket.path.ends_with("latest.tex")
        ));
    }
}
