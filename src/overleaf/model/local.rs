//! New files have a local identity until a server listing gives them an
//! Overleaf ID. The normal tree checkpoint and document journals are the
//! durable outbox. Only eligible entries in a linked folder are considered.
use super::*;

const PREFIX: &str = "ttt-local-";

impl Entry {
    pub(crate) fn awaiting_creation(&self) -> bool {
        self.id.starts_with(PREFIX)
    }
}

impl Model {
    pub(crate) fn create_locally(
        &mut self,
        path: String,
        source: Option<String>,
    ) -> Result<Entry, String> {
        let kind = if source.is_some() {
            EntryKind::Doc
        } else {
            EntryKind::Folder
        };
        Ok(self.stage_local(vec![(path, kind, source)])?.remove(0))
    }
    pub(crate) fn stage_local(
        &mut self,
        changes: Vec<(String, EntryKind, Option<String>)>,
    ) -> Result<Vec<Entry>, String> {
        let ProjectState::Ready { tree, .. } = &mut self.project else {
            return Err("Open an Overleaf project first.".into());
        };
        let mut added = Vec::new();
        let mut documents = Vec::new();
        let mut entries = tree.entries().to_vec();
        for (path, kind, source) in changes {
            let entry = Entry {
                id: format!(
                    "{PREFIX}{}",
                    hex::encode(super::super::workspace_session::new_profile_id())
                ),
                path,
                kind,
            };
            entries.push(entry.clone());
            if let Some(source) = source {
                check_source(&source)?;
                let mut document = Document::new(String::new());
                document.edit(source.clone(), false);
                document.queue_offline_save(&source);
                documents.push((entry.id.clone(), document));
            }
            added.push(entry);
        }
        *tree = Tree::new(tree.name.clone(), tree.main.clone(), entries)?;
        self.documents.extend(documents);
        Ok(added)
    }

    /// Reconcile a fresh server listing before committing the new indexes.
    /// Matching a path never verifies its contents. Even after adoption, an
    /// authoritative Document is required for a three-way merge or upload.
    pub(super) fn overlay_creations(&mut self, remote: Tree) -> Result<Tree, String> {
        if remote.entries().iter().any(Entry::awaiting_creation) {
            return Err("Unexpected local ID in an Overleaf listing.".into());
        }
        let Some(previous) = self.tree() else {
            return Ok(remote);
        };
        let mut kept = Vec::new();
        let mut adopted = Vec::new();
        for local in previous
            .entries()
            .iter()
            .filter(|entry| entry.awaiting_creation())
        {
            if let Some(id) = remote.id_for_path(&local.path) {
                if remote.entry(id).is_none_or(|entry| {
                    entry.kind != local.kind
                        && !(local.kind == EntryKind::File && entry.kind == EntryKind::Doc)
                }) || self.documents.contains_key(id)
                {
                    return Err(format!(
                        "A different Overleaf entry now occupies {}. Your local copy is preserved.",
                        local.path
                    ));
                }
                adopted.push((local.id.clone(), id.to_owned()));
            } else {
                kept.push(local.clone());
            }
        }
        let merged = if kept.is_empty() {
            remote
        } else {
            let mut entries = remote.entries().to_vec();
            entries.extend(kept);
            Tree::new(remote.name, remote.main, entries)?
        };
        for (old, id) in adopted {
            if let Some(mut document) = self.documents.remove(&old) {
                document.checkpoint = None;
                document.authority = DocumentAuthority::Cached;
                self.documents.insert(id, document);
            }
        }
        Ok(merged)
    }
}
