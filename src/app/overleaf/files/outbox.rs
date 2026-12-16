//! A committed local entry waits for a confirmed parent and a fresh write
//! capability. Sending a request is never itself proof that the file exists.
use super::*;

#[derive(Default)]
pub(super) enum Delivery {
    #[default]
    Ready,
    Waiting {
        epoch: u64,
        request: u64,
        path: String,
        started: Instant,
    },
    Reconcile {
        epoch: u64,
    },
}

impl State {
    pub(super) fn remote_writable(&self, epoch: u64) -> bool {
        matches!(self.access,FileAccess::Writable{epoch: granted} if granted==epoch)
    }

    pub(super) fn delivery_result(
        &mut self,
        epoch: u64,
        request: u64,
        path: Option<&str>,
        error: Option<&str>,
    ) -> Option<Result<(), String>> {
        let Delivery::Waiting {
            epoch: owner,
            request: ticket,
            path: expected,
            ..
        } = &self.delivery
        else {
            return None;
        };
        if epoch != *owner || request != *ticket {
            return None;
        }
        if error.is_some() || path != Some(expected) {
            self.delivery = Delivery::Reconcile { epoch };
            return Some(Err(format!(
                "Saved locally. {} Refresh Overleaf to check the file list.",
                error.unwrap_or("Overleaf did not confirm the new file.")
            )));
        }
        self.delivery = Delivery::Ready;
        Some(Ok(()))
    }
}

impl EditorApp {
    pub(super) fn create_in_working_copy(&mut self, dialog: &Dialog) -> Result<(), String> {
        let connection = self.overleaf.connection.as_mut().unwrap();
        let path = if dialog.parent.is_empty() {
            dialog.name.clone()
        } else {
            format!("{}/{}", dialog.parent, dialog.name)
        };
        let target = connection.root.join(crate::overleaf::validate_path(&path)?);
        if target.symlink_metadata().is_ok() {
            return Err(format!(
                "{path} already exists on disk. Choose a different name."
            ));
        }
        let source = match dialog.action {
            FileAction::CreateFolder => None,
            FileAction::CreateFile => Some(String::new()),
            FileAction::Duplicate => {
                let document = dialog
                    .id
                    .as_deref()
                    .and_then(|id| connection.model.document(id))
                    .filter(|doc| doc.checkpoint.is_some() && doc.conflict().is_none())
                    .ok_or("The original file has not been saved locally yet.")?;
                Some(document.source().to_owned())
            }
            _ => return Err("This operation requires a confirmed Overleaf entry.".into()),
        };
        let entry = connection.model.create_locally(path, source.clone())?;
        let tree = connection.model.tree().unwrap().clone();
        let snapshot = Arc::new(remote_snapshot(&connection.root, &tree));
        if let Some(workspace) = &mut self.overleaf.workspace {
            workspace.apply_shared(snapshot);
        } else {
            self.overleaf.workspace = Some(WorkspaceTree::from_shared(snapshot));
        }
        self.overleaf.tree_pending = Some(tree);
        self.overleaf.files.operation = Operation::Idle;
        self.explorer.select_path(target);
        if let Some(source) = source {
            if !source.is_empty() {
                self.overleaf
                    .offline
                    .saved_sources
                    .insert(entry.id.clone(), source.clone());
            }
            self.arm_overleaf_navigation();
            self.overleaf.open_after = Some(entry.id.clone());
            self.overleaf.queue(MirrorWork {
                checkpoint: true,
                entry,
                data: MirrorData::Document(String::new()),
                save: None,
            });
        }
        self.report_action(
            NoticeKind::Info,
            format!("Creating {} locally", dialog.name),
        );
        if let Some(context) = &self.overleaf.context {
            context.request_repaint();
        }
        Ok(())
    }

    pub(in crate::app::overleaf) fn deliver_local_creations(&mut self, context: &egui::Context) {
        let state = &mut self.overleaf;
        let Some(connection) = &state.connection else {
            return;
        };
        let epoch = state.epoch;
        if !connection.persistent()
            || !connection.online()
            || connection.model.epoch() != epoch
            || state.authentication.required()
            || state.offline.departed
            || state.mirror_profile() != state.browser_profile
            || state.browser.is_none()
            || state.save.active()
            || state.io.is_running()
            || state.tree_pending.is_some()
            || !state.queued.is_empty()
            || !state.files.remote_writable(epoch)
            || state.files.pending().is_some()
            || connection.root != self.workspace_root
        {
            return;
        }
        match &state.files.delivery {
            Delivery::Waiting {
                epoch: owner,
                started,
                ..
            } if *owner == epoch => {
                let wait = SAVE_TIMEOUT.saturating_sub(started.elapsed());
                if wait.is_zero() {
                    state.files.delivery = Delivery::Reconcile { epoch };
                    state.error = Some(
                        "Saved locally. Refresh to check whether Overleaf created the file.".into(),
                    );
                } else {
                    context.request_repaint_after(wait)
                }
                return;
            }
            Delivery::Reconcile { epoch: owner } if *owner == epoch => return,
            _ => {}
        }
        let Some(tree) = connection.model.tree() else {
            return;
        };
        let Some(entry) = tree.entries().iter().find(|e| {
            e.awaiting_creation()
                && (e.kind == EntryKind::Folder
                    || connection
                        .model
                        .document(&e.id)
                        .is_some_and(|d| d.checkpoint.is_some()))
        }) else {
            return;
        };
        let (parent, name) = entry.path.rsplit_once('/').unwrap_or(("", &entry.path));
        if !parent.is_empty()
            && tree
                .id_for_path(parent)
                .and_then(|id| tree.entry(id))
                .is_none_or(|e| e.kind != EntryKind::Folder || e.awaiting_creation())
        {
            return;
        }
        if validate_name(name).is_err() {
            return;
        }
        let Some(request) = state
            .files
            .next_request
            .checked_add(1)
            .filter(|n| *n <= 9_007_199_254_740_991)
        else {
            return;
        };
        state.files.next_request = request;
        let command = BrowserCommand::FileAction {
            epoch,
            request,
            action: if entry.kind == EntryKind::Folder {
                FileAction::CreateFolder
            } else {
                FileAction::CreateFile
            },
            id: None,
            path: None,
            parent: Some(parent.into()),
            name: Some(name.into()),
        };
        match state.send(command) {
            Ok(()) => {
                state.files.delivery = Delivery::Waiting {
                    epoch,
                    request,
                    path: entry.path.clone(),
                    started: Instant::now(),
                };
                context.request_repaint_after(SAVE_TIMEOUT);
            }
            Err(error) => {
                state.files.delivery = Delivery::Reconcile { epoch };
                state.error = Some(error);
            }
        }
    }
}
