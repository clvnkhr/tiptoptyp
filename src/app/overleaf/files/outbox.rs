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
        self.transfer.finish();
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
    /// Apply a reviewed edit through the same document, undo and checkpoint
    /// path as a typed edit. The current editor keeps focus and selection.
    pub(in crate::app) fn update_overleaf_source(
        &mut self,
        path: &Path,
        before: &str,
        after: &str,
        context: &egui::Context,
    ) -> Result<(), String> {
        if after.len() > crate::overleaf::MAX_SOURCE_BYTES {
            return Err("The document is too large for Overleaf.".into());
        }
        let tab = self.source_tab_for_path(path);
        if !self.overleaf_persistent_path(path)
            || !self.working_source_available(path)
            || self
                .overleaf_entry(path)
                .and_then(|entry| self.overleaf.connection.as_ref()?.model.document(&entry.id))
                .is_none_or(|d| d.source() != before)
            || tab.is_some_and(|id| {
                self.document_for_tab(id)
                    .is_none_or(|doc| doc.is_dirty() || doc.source() != before)
            })
        {
            return Err(
                "The working copy changed. Reopen the bibliography and review the entry again."
                    .into(),
            );
        }
        if self.document_workflow.save_in_flight() || self.overleaf.save.operation().is_some() {
            return Err("A save is in progress. Try importing again when it finishes.".into());
        }
        self.apply_reviewed_source_changes(
            vec![tex_refactor::rename::Change {
                path: path.to_owned(),
                before: before.into(),
                after: after.into(),
                count: 1,
                new_key_bytes: before.len()..before.len(),
                tab,
            }],
            context,
        );
        let id = self
            .source_tab_for_path(path)
            .ok_or("The bibliography tab was closed.")?;
        if !self.submit_overleaf_save(id, path, context) {
            return Err("The bibliography edit is open in ttt. Save that tab to finish.".into());
        }
        Ok(())
    }

    pub(in crate::app) fn overleaf_source_committed(
        &self,
        path: &Path,
        expected: &str,
    ) -> Result<bool, String> {
        let error =
            "The local bibliography save did not complete. Check the working copy before retrying.";
        let entry = self.overleaf_entry(path).ok_or(error)?;
        let state = &self.overleaf;
        if state.offline.checkpoint_failed.contains(&entry.id)
            || state.blocked.contains(&entry.id)
            || state.offline.disk_untrusted.contains(&entry.id)
        {
            return Err(error.into());
        }
        if state
            .offline
            .recovery_sources
            .get(&entry.id)
            .is_some_and(|s| s == expected)
        {
            return Ok(true);
        }
        if state.io.is_running()
            || state.queued.iter().any(|work| work.entry.id == entry.id)
            || state.offline.checkpoint_waiting.contains(&entry.id)
        {
            return Ok(false);
        }
        Err(error.into())
    }

    pub(super) fn create_in_working_copy(&mut self, dialog: &Dialog) -> Result<(), String> {
        let connection = self.overleaf.connection.as_mut().unwrap();
        let path = if dialog.parent.is_empty() {
            dialog.name.clone()
        } else {
            format!("{}/{}", dialog.parent, dialog.name)
        };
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
        let target = connection.root.join(crate::overleaf::validate_path(&path)?);
        self.create_overleaf_local_entry(&target, source, true)?;
        self.overleaf.files.operation = Operation::Idle;
        Ok(())
    }

    pub(in crate::app) fn create_overleaf_local_entry(
        &mut self,
        target: &Path,
        source: Option<String>,
        open: bool,
    ) -> Result<(), String> {
        let connection = self
            .overleaf
            .connection
            .as_mut()
            .filter(|c| c.persistent() && self.workspace_root == c.root)
            .ok_or("Open the saved Overleaf workspace to create a file here.")?;
        let path = target
            .strip_prefix(&connection.root)
            .ok()
            .and_then(Path::to_str)
            .ok_or("Choose a folder inside this project.")?
            .to_owned();
        crate::overleaf::validate_path(&path)?;
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", &path));
        validate_name(name)?;
        let tree = connection.model.tree().ok_or("Open the project first.")?;
        if !parent.is_empty()
            && tree
                .id_for_path(parent)
                .and_then(|id| tree.entry(id))
                .is_none_or(|e| e.kind != EntryKind::Folder)
        {
            return Err("Choose an existing project folder.".into());
        }
        if !matches!(target.symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
            return Err(format!(
                "{path} already exists or is inaccessible. Choose a different name."
            ));
        }
        let entry = connection.model.create_locally(path, source.clone())?;
        let tree = connection.model.tree().unwrap().clone();
        let snapshot = Arc::new(remote_snapshot(&connection.root, &tree));
        if let Some(workspace) = &mut self.overleaf.workspace {
            workspace.apply_shared(snapshot);
        } else {
            self.overleaf.workspace = Some(WorkspaceTree::from_shared(snapshot));
        }
        self.overleaf.tree_pending = Some(tree);
        if open {
            self.explorer.select_path(target.to_owned());
        }
        if let Some(source) = source {
            if !source.is_empty() {
                self.overleaf
                    .offline
                    .saved_sources
                    .insert(entry.id.clone(), source.clone());
            }
            if open {
                self.arm_overleaf_navigation();
                self.overleaf.open_after = Some(entry.id.clone());
            }
            self.overleaf.queue(MirrorWork {
                checkpoint: true,
                entry,
                data: MirrorData::Document(String::new()),
                save: None,
            });
        }
        self.report_action(
            NoticeKind::Info,
            format!(
                "Creating {} locally",
                target.file_name().unwrap().to_string_lossy()
            ),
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
                && (e.kind != EntryKind::Doc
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
        let command = if entry.kind == EntryKind::File {
            match state.files.transfer.prepare(
                epoch,
                &connection.root,
                &entry.path,
                request,
                context,
            ) {
                Ok(Some(command)) => command,
                Ok(None) => return,
                Err(error) => {
                    state.files.delivery = Delivery::Reconcile { epoch };
                    state.error = Some(error);
                    return;
                }
            }
        } else {
            BrowserCommand::FileAction {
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
            }
        };
        state.files.next_request = request;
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
