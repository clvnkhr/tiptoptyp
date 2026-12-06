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
const WINDOW_LOG: u32 = 20;

#[derive(Deserialize, Serialize)]
pub(crate) struct Archive {
    version: u32,
    fingerprint: u64,
    projection: Option<String>,
    history: History<CCursorRange>,
}

fn name(path: &Path, compressed: bool) -> String {
    let identity = Sha256::digest(path.as_os_str().as_encoded_bytes());
    use std::fmt::Write as _;
    let mut name = "undo-history-".to_owned();
    for byte in identity {
        write!(name, "{byte:02x}").unwrap();
    }
    name.push_str(".json");
    if compressed {
        name.push_str(".zst");
    }
    name
}

struct ArchiveWriter<W> {
    writer: W,
    remaining: u64,
    exceeded: bool,
}

impl<W: Write> Write for ArchiveWriter<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() as u64 > self.remaining {
            self.exceeded = true;
            return Err(io::Error::other(
                "Undo history exceeds the archive size limit",
            ));
        }
        let written = self.writer.write(bytes)?;
        self.remaining -= written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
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

    pub(crate) fn store(&self, path: &Path, source: &[u8]) -> io::Result<()> {
        if tiptoptyp::save_transaction::fingerprint(source) != self.fingerprint {
            return Ok(());
        }
        crate::resource_lock::with_resource(path, || {
            if !contents_match(regular_file(path)?, source)? {
                return Ok(());
            }
            let root = path
                .parent()
                .ok_or_else(|| io::Error::other("No file directory"))?;
            let private = crate::private_workspace::PrivateWorkspace::open(root)?;
            let mut temp = tempfile::NamedTempFile::new_in(private.path())?;
            if !self.write_encoded(temp.as_file_mut(), MAX_ARCHIVE)?
                || temp.as_file().metadata()?.len() > MAX_ARCHIVE
            {
                return Ok(());
            }
            temp.as_file().sync_all()?;
            temp.persist(private.path().join(name(path, true)))?;
            Ok(())
        })
    }

    fn write_encoded(&self, output: impl Write, limit: u64) -> io::Result<bool> {
        let mut encoder = zstd::stream::write::Encoder::new(output, 1)?;
        encoder.window_log(WINDOW_LOG)?;
        let mut bounded = ArchiveWriter {
            writer: io::BufWriter::new(encoder),
            remaining: limit,
            exceeded: false,
        };
        if let Err(error) = serde_json::to_writer(&mut bounded, self) {
            return if bounded.exceeded {
                Ok(false)
            } else {
                Err(error.into())
            };
        }
        bounded
            .writer
            .into_inner()
            .map_err(|err| err.into_error())?
            .finish()?;
        Ok(true)
    }
}

fn contents_match(mut disk: fs::File, source: &[u8]) -> io::Result<bool> {
    if disk.metadata()?.len() != source.len() as u64 {
        return Ok(false);
    }
    let mut buffer = [0_u8; 8 * 1024];
    for chunk in source.chunks(buffer.len()) {
        let read = &mut buffer[..chunk.len()];
        if let Err(error) = disk.read_exact(read) {
            return if error.kind() == io::ErrorKind::UnexpectedEof {
                Ok(false)
            } else {
                Err(error)
            };
        }
        if read != chunk {
            return Ok(false);
        }
    }
    Ok(disk.read(&mut buffer[..1])? == 0)
}

fn decode(input: impl Read) -> Option<Archive> {
    let mut reader = io::BufReader::new(input.take(MAX_ARCHIVE + 1));
    let archive = serde_json::from_reader(&mut reader).ok()?;
    (reader.get_ref().limit() > 0).then_some(archive)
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
    let archive = match regular_file(&private.join(name(&path, true))) {
        Ok(file) => {
            if file.metadata().ok()?.len() > MAX_ARCHIVE {
                return None;
            }
            let mut decoder = zstd::stream::read::Decoder::new(file.take(MAX_ARCHIVE)).ok()?;
            decoder.window_log_max(WINDOW_LOG).ok()?;
            decode(decoder)?
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // Existing workspaces keep their source-bound checkpoints until
            // their first save writes a compressed archive.
            decode(regular_file(&private.join(name(&path, false))).ok()?)?
        }
        Err(_) => return None,
    };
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
        archive.store(&path, b"root").unwrap();
        let stored = path
            .parent()
            .unwrap()
            .join(crate::private_workspace::PRIVATE_DIRECTORY_NAME)
            .join(name(&path, true));
        assert_eq!(&fs::read(stored).unwrap()[..4], &[0x28, 0xb5, 0x2f, 0xfd]);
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
    fn archive_reduces_disk_writes_and_stops_serializing_at_the_plaintext_limit() {
        let source = "\\section{A repeated chapter title}\n".repeat(2_000);
        let mut document = crate::document::DocumentSession::new(
            WindowSessionId::new(1),
            source,
            DocumentKind::Tex,
        );
        document.edit(CCursorRange::default(), |text| text.push_str("An edit"));
        let archive = Archive::checkpoint(&document, document.source().as_bytes()).unwrap();
        let previous_size = serde_json::to_vec(&archive).unwrap().len();

        let mut encoded = Vec::new();
        assert!(archive.write_encoded(&mut encoded, MAX_ARCHIVE).unwrap());
        assert!(encoded.len() < previous_size / 4);
        let mut decoded = zstd::stream::read::Decoder::new(encoded.as_slice()).unwrap();
        decoded.window_log_max(WINDOW_LOG).unwrap();
        assert_eq!(decode(decoded).unwrap().fingerprint, archive.fingerprint);

        let mut rejected = Vec::new();
        assert!(!archive.write_encoded(&mut rejected, 128).unwrap());
        assert!(rejected.len() <= 128);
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
            private.path().join(name(&path, false)),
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
