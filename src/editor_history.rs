//! Persistent, source-bound checkpoints in the same private store as app data.
use eframe::egui::text::CCursorRange;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tiptoptyp_core::editor_history::History;

const VERSION: u32 = 1;
const MAX_ARCHIVE: u64 = 32 * 1024 * 1024;

#[derive(Deserialize, Serialize)]
pub(crate) struct Archive {
    version: u32,
    fingerprint: u64,
    projection: Option<String>,
    history: History<CCursorRange>,
}

fn name(path: &Path) -> String {
    let identity = Sha256::digest(path.as_os_str().as_encoded_bytes());
    use std::fmt::Write as _;
    let mut name = "undo-history-".to_owned();
    for byte in identity {
        write!(name, "{byte:02x}").unwrap();
    }
    name.push_str(".json");
    name
}

impl Archive {
    pub(crate) fn checkpoint(
        document: &crate::document::DocumentSession,
        disk: &[u8],
    ) -> Option<Self> {
        let history = document.history_checkpoint()?;
        Some(Self {
            version: VERSION,
            fingerprint: tiptoptyp::save_transaction::fingerprint(disk),
            projection: document.config().map(|config| config.package.clone()),
            history,
        })
    }

    pub(crate) fn store(&self, path: &Path) -> io::Result<()> {
        crate::resource_lock::with_resource(path, || {
            let file = regular_file(path)?;
            let mut source = Vec::new();
            file.take(MAX_ARCHIVE + 1).read_to_end(&mut source)?;
            if source.len() as u64 > MAX_ARCHIVE
                || tiptoptyp::save_transaction::fingerprint(&source) != self.fingerprint
            {
                return Ok(());
            }
            let root = path
                .parent()
                .ok_or_else(|| io::Error::other("No file directory"))?;
            let private = crate::private_workspace::PrivateWorkspace::open(root)?;
            let mut temp = tempfile::NamedTempFile::new_in(private.path())?;
            {
                let mut writer = io::BufWriter::new(temp.as_file_mut());
                serde_json::to_writer(&mut writer, self)?;
                writer.flush()?;
            }
            if temp.as_file().metadata()?.len() > MAX_ARCHIVE {
                return Ok(());
            }
            temp.as_file().sync_all()?;
            temp.persist(private.path().join(name(path)))?;
            Ok(())
        })
    }
}

pub(crate) fn load(
    path: PathBuf,
    fingerprint: u64,
    projection: Option<String>,
) -> Option<History<CCursorRange>> {
    let root = path.parent()?;
    let private = root.join(crate::private_workspace::PRIVATE_DIRECTORY_NAME);
    let metadata = fs::symlink_metadata(&private).ok()?;
    if !metadata.file_type().is_dir() || private.canonicalize().ok()? != private {
        return None;
    }
    let file = regular_file(&private.join(name(&path))).ok()?;
    let archive: Archive =
        serde_json::from_reader(io::BufReader::new(file.take(MAX_ARCHIVE + 1))).ok()?;
    (archive.version == VERSION
        && archive.fingerprint == fingerprint
        && archive.projection == projection)
        .then_some(archive.history)
}

fn regular_file(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK);
    }
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file() || metadata.len() > MAX_ARCHIVE {
        return Err(io::Error::other(
            "History requires a regular file within the size limit",
        ));
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("History requires a regular file"));
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiptoptyp_core::document::{DocumentKind, WindowSessionId};

    #[test]
    fn saved_branch_tree_reopens_with_both_redo_paths_and_rejects_external_source() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap().join("paper.tex");
        let owner = WindowSessionId::new(3);
        let mut document = crate::document::DocumentSession::new(owner, "root", DocumentKind::Tex);
        let cursor = CCursorRange::default();
        document.edit(cursor, |text| text.push('A'));
        document.history_step(false, cursor).unwrap();
        document.edit(cursor, |text| text.push('B'));
        document.history_step(false, cursor).unwrap();
        assert!(document.has_alternate_redo());
        fs::write(&path, "root").unwrap();
        let archive = Archive::checkpoint(&document, b"root").unwrap();
        archive.store(&path).unwrap();
        assert!(load(path.clone(), 0, None).is_none());
        assert!(
            load(
                path.clone(),
                archive.fingerprint,
                Some("different syntax".into())
            )
            .is_none()
        );
        let mut reopened = crate::document::DocumentSession::new(owner, "root", DocumentKind::Tex);
        assert!(reopened.restore_history(load(path.clone(), archive.fingerprint, None).unwrap()));
        reopened.history_step(true, cursor).unwrap();
        assert_eq!(reopened.source(), "rootB");
        reopened.history_step(false, cursor).unwrap();
        reopened.redo_alternate(cursor).unwrap();
        assert_eq!(reopened.source(), "rootA");
        let mut changed =
            crate::document::DocumentSession::new(owner, "external", DocumentKind::Tex);
        assert!(!changed.restore_history(load(path, archive.fingerprint, None).unwrap()));
    }

    #[test]
    fn full_snapshot_archive_restores_undo_without_inventing_dates() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().canonicalize().unwrap().join("paper.tex");
        let saved = "rootα";
        fs::write(&path, saved).unwrap();
        let fingerprint = tiptoptyp::save_transaction::fingerprint(saved.as_bytes());
        let cursor = CCursorRange::default();
        let archive = serde_json::json!({
            "version": VERSION,
            "fingerprint": fingerprint,
            "projection": null,
            "history": {
                "current": 1,
                "nodes": [
                    {"parent": null, "preferred": 1, "source": "root", "cursor": cursor},
                    {"parent": 0, "preferred": null, "source": "rootα", "cursor": null}
                ]
            }
        });
        let private =
            crate::private_workspace::PrivateWorkspace::open(path.parent().unwrap()).unwrap();
        fs::write(
            private.path().join(name(&path)),
            serde_json::to_vec(&archive).unwrap(),
        )
        .unwrap();

        let mut reopened = crate::document::DocumentSession::new(
            WindowSessionId::new(3),
            saved,
            DocumentKind::Tex,
        );
        assert!(reopened.restore_history(load(path, fingerprint, None).unwrap()));
        assert!(
            reopened
                .history_entries()
                .all(|entry| entry.timestamp.is_none())
        );
        reopened.history_step(false, cursor).unwrap();
        assert_eq!(reopened.source(), "root");
        reopened.edit(cursor, |source| source.push('β'));
        assert!(
            reopened
                .current_history_entry()
                .unwrap()
                .timestamp
                .is_some()
        );
    }
}
