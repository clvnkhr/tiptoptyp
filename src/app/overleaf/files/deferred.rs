//! Server-owned paths stay usable until a confirmed listing moves them.
//! Session data describes intent. It cannot authorize a destructive request.
use super::*;
use crate::overleaf::workspace_session::FileIntent;
use sha2::{Digest, Sha256};

fn contents(connection: &Connection, entry: &Entry) -> Option<[u8; 32]> {
    let tree = connection.model.tree()?;
    let mut hash = Sha256::new();
    for item in tree
        .entries()
        .iter()
        .filter(|item| item.id == entry.id || Path::new(&item.path).starts_with(&entry.path))
    {
        if item.awaiting_creation() || item.kind == EntryKind::File {
            // Binary assets have no verified text baseline. Ask again after refresh.
            return None;
        }
        hash.update(serde_json::to_vec(item).ok()?);
        if item.kind == EntryKind::Doc {
            let doc = connection.model.document(&item.id)?;
            if doc.is_dirty() || doc.conflict().is_some() || doc.checkpoint.is_none() {
                return None;
            }
            hash.update(Sha256::digest(doc.source().as_bytes()));
        }
    }
    Some(hash.finalize().into())
}

impl EditorApp {
    pub(super) fn defer_overleaf_change(&mut self, dialog: &Dialog) -> Result<(), String> {
        let connection = self.overleaf.connection.as_ref().unwrap();
        let entry = connection
            .model
            .tree()
            .and_then(|t| t.entry(dialog.id.as_deref()?))
            .ok_or("This Overleaf file is no longer in the project.")?;
        let intent = FileIntent {
            action: dialog.action,
            entry: entry.clone(),
            parent: dialog.parent.clone(),
            name: dialog.name.clone(),
            digest: (dialog.action == FileAction::Delete)
                .then(|| contents(connection, entry))
                .flatten(),
        };
        let offline = &mut self.overleaf.offline;
        let session = offline
            .session
            .as_mut()
            .ok_or("Wait for the project to open.")?;
        session.enqueue(intent.clone())?;
        offline.approved_changes.insert(entry.id.clone(), intent);
        self.overleaf.files.operation = Operation::Idle;
        self.report_action(
            NoticeKind::Info,
            format!(
                "{} queued for reconnect. {} stays in place until Overleaf confirms.",
                dialog.primary(),
                dialog.path
            ),
        );
        if let Some(ctx) = &self.overleaf.context {
            ctx.request_repaint();
        }
        Ok(())
    }

    pub(in crate::app::overleaf) fn deliver_file_intent(&mut self, ctx: &egui::Context) {
        let state = &self.overleaf;
        let Some(intent) = state
            .offline
            .session
            .as_ref()
            .and_then(|session| session.file_changes.first())
        else {
            return;
        };
        let Some(connection) = state.connection.as_ref() else {
            return;
        };
        if !connection.online()
            || !connection.persistent()
            || connection.model.epoch() != state.epoch
            || state.authentication.required()
            || state.offline.departed
            || state.offline.restoring_pages()
            || state.mirror_profile() != state.browser_profile
            || state.browser.is_none()
            || state.save.active()
            || state.io.is_running()
            || state.tree_pending.is_some()
            || !state.queued.is_empty()
            || connection.hydration.pending()
            || !state.files.remote_writable(state.epoch)
            || state.files.dialog().is_some()
            || state.files.delivering(state.epoch)
            || connection.root != self.workspace_root
            || self.document_flow_busy()
            || self.process_close_pending()
            || state.review.is_some()
            || !state.offline.saved()
        {
            return;
        }
        let Some(tree) = connection.model.tree() else {
            return;
        };
        if tree.entries().iter().any(Entry::awaiting_creation) {
            return;
        }
        let intent = intent.clone();
        let path = connection.root.join(&intent.entry.path);
        let action = match intent.action {
            FileAction::Rename => Action::Rename(path.clone()),
            FileAction::Move => Action::Move(path.clone()),
            FileAction::Delete => Action::Delete(path.clone()),
            _ => unreachable!("workspace session validates file intents"),
        };
        let current = tree.entry(&intent.entry.id);
        let same = current == Some(&intent.entry);
        let dirty = self.tabs.ids().any(|tab| {
            self.document_for_tab(tab).is_some_and(|doc| {
                doc.is_dirty() && doc.path().as_ref().is_some_and(|p| p.starts_with(&path))
            })
        });
        if dirty {
            return;
        }
        let changed = if intent.action == FileAction::Delete {
            intent.digest.is_none() || intent.digest != contents(connection, &intent.entry)
        } else {
            false
        };
        let approved = state.offline.approved_changes.get(&intent.entry.id) == Some(&intent);
        // Transfer this request to the normal confirmation form. A retry
        // after an uncertain receipt must never replay a deletion blindly.
        self.overleaf
            .offline
            .session
            .as_mut()
            .unwrap()
            .file_changes
            .remove(0);
        self.overleaf
            .offline
            .approved_changes
            .remove(&intent.entry.id);
        ctx.request_repaint();
        if !same {
            self.report_action(
                NoticeKind::Info,
                format!(
                    "{} changed on Overleaf. Check its current location before retrying.",
                    intent.entry.path
                ),
            );
            return;
        }
        self.begin_overleaf_file_action(action);
        let Some(dialog) = self.overleaf.files.dialog_mut() else {
            return;
        };
        dialog.name = intent.name;
        dialog.parent = intent.parent;
        if !approved || changed {
            dialog.error = Some(if changed {
                "The contents may have changed. Review before deleting.".into()
            } else {
                "Confirm this queued change from the previous session.".into()
            });
            return;
        }
        self.submit_overleaf_file_action();
    }
}
