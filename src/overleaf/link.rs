//! Initial sync is a two-way import, never a deletion. The reviewed bytes
//! become the common ancestor for subsequent offline three-way merges.
#[cfg(unix)]
use super::mirror::unix;
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
#[cfg(all(test, unix))]
use std::fs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    Upload,
    Download,
    Decide,
    Local,
    Remote,
    Both,
}
#[derive(Clone, PartialEq, Eq, Debug)]
struct Fingerprint {
    len: usize,
    hash: [u8; 32],
}
fn digest(data: &[u8]) -> Fingerprint {
    Fingerprint {
        len: data.len(),
        hash: Sha256::digest(data).into(),
    }
}
#[derive(Clone, Debug)]
pub(crate) struct Difference {
    pub(crate) path: String,
    pub(crate) choice: Choice,
    pub(crate) text: bool,
    pub(crate) folder: bool,
    local: Option<Fingerprint>,
    cloud: Option<Fingerprint>,
}
pub(crate) struct Plan {
    pub(crate) root: PathBuf,
    pub(crate) tree: Tree,
    pub(crate) files: Vec<Difference>,
    local: disk::Listing,
    // Include unchanged entries so a change behind the review invalidates it.
    fingerprints: BTreeMap<String, (Option<Fingerprint>, Option<Fingerprint>)>,
}
const STALE: &str = "Files changed during review. Compare the folders again before syncing.";
fn read_exact(root: &Path, path: &str, expected: Option<&Fingerprint>) -> Result<Vec<u8>, String> {
    let Some(expected) = expected else {
        return Ok(vec![]);
    };
    let data = disk::read(root, path)?;
    if &digest(&data) != expected {
        return Err(STALE.into());
    }
    Ok(data)
}
impl Difference {
    pub(crate) fn sources(&self, local: &Path, remote: &Path) -> Result<(String, String), String> {
        let text = |bytes| String::from_utf8(bytes).map_err(|_| "Binary file".to_owned());
        Ok((
            text(read_exact(remote, &self.path, self.cloud.as_ref())?)?,
            text(read_exact(local, &self.path, self.local.as_ref())?)?,
        ))
    }
}
pub(crate) fn compare(root: &Path, remote: &Path, tree: &Tree) -> Result<Plan, String> {
    if StoredProject::from_path(root)?.is_some() {
        return Err("This folder is already connected to Overleaf.".into());
    }
    let local = disk::scan(root)?;
    let mut paths: BTreeSet<_> = local.keys().cloned().collect();
    paths.extend(tree.entries().iter().map(|e| e.path.clone()));
    let mut files = vec![];
    let mut fingerprints = BTreeMap::new();
    for path in paths {
        let entry = tree.id_for_path(&path).and_then(|id| tree.entry(id));
        let on_disk = local.get(&path).copied();
        let folder = entry
            .map(|e| e.kind == EntryKind::Folder)
            .or(on_disk)
            .unwrap();
        let exists = match root.join(&path).symlink_metadata() {
            Ok(m) if m.is_symlink() || m.is_dir() != folder || !(m.is_dir() || m.is_file()) => {
                return Err(format!(
                    "Move the file, link or folder blocking {path} before syncing."
                ));
            }
            Ok(_) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(e.to_string()),
        };
        let a = if exists && !folder {
            Some(disk::read(root, &path)?)
        } else {
            None
        };
        let b = if entry.is_some() && !folder {
            Some(disk::read(remote, &path)?)
        } else {
            None
        };
        let local_digest = a.as_deref().map(digest);
        let cloud_digest = b.as_deref().map(digest);
        fingerprints.insert(path.clone(), (local_digest.clone(), cloud_digest.clone()));
        let choice = match (exists, entry.is_some()) {
            (true, true) if a == b => continue,
            (true, true) if on_disk.is_none() => {
                return Err(format!(
                    "{path} is excluded locally and differs on Overleaf. Move it or change its ignore rule before syncing."
                ));
            }
            (true, true) => Choice::Decide,
            (true, false) => Choice::Upload,
            (false, true) => Choice::Download,
            _ => return Err(STALE.into()),
        };
        let text = !folder
            && entry.is_none_or(|e| e.kind == EntryKind::Doc)
            && [a, b].into_iter().flatten().all(|v| {
                v.len() <= MAX_SOURCE_BYTES && !v.contains(&0) && std::str::from_utf8(&v).is_ok()
            });
        files.push(Difference {
            path,
            choice,
            text,
            folder,
            local: local_digest,
            cloud: cloud_digest,
        });
    }
    files.sort_by_key(|row| row.choice != Choice::Decide);
    Ok(Plan {
        root: root.into(),
        tree: tree.clone(),
        files,
        local,
        fingerprints,
    })
}

#[cfg(unix)]
fn msg(e: std::io::Error) -> String {
    e.to_string()
}
const MARKER: &str = ".tiptoptyp/overleaf-project.json";
const METADATA: [&str; 5] = [
    ".tiptoptyp/overleaf-sync",
    ".tiptoptyp/overleaf-files.json",
    workspace_session::SESSION_PATH,
    workspace_session::LINK_PATH,
    MARKER,
];

#[cfg(unix)]
pub(crate) fn forget(root: &Path, project: &ProjectUrl) -> Result<(), String> {
    let dir = unix::root_directory_existing(root).map_err(msg)?;
    let _guard = unix::sync_lock(&dir).map_err(msg)?;
    let Some(current) = StoredProject::from_path(root)? else {
        return Ok(());
    };
    if current.project != *project || current.root != root || !current.persistent {
        return Err("The workspace association has changed.".into());
    }
    let archive = PathBuf::from(".tiptoptyp").join(format!(
        "detached-{}",
        hex::encode(workspace_session::new_profile_id())
    ));
    let destination = unix::directory(&dir, &archive, true).map_err(msg)?;
    let mut moved = vec![];
    for name in METADATA {
        let path = Path::new(name);
        let leaf = Path::new(path.file_name().unwrap());
        match unix::relocate(&dir, &destination, path, leaf) {
            Ok(()) => moved.push((path, leaf)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && name != MARKER => {}
            Err(e) => {
                for (old, new) in moved.into_iter().rev() {
                    unix::relocate(&destination, &dir, new, old).map_err(msg)?;
                }
                return Err(msg(e));
            }
        }
    }
    Ok(())
}
#[cfg(not(unix))]
pub(crate) fn forget(_: &Path, _: &ProjectUrl) -> Result<(), String> {
    Err("Overleaf storage requires Unix.".into())
}

#[cfg(unix)]
pub(crate) fn apply(
    plan: &Plan,
    remote: &Path,
    project: &ProjectUrl,
    profile: [u8; 16],
) -> Result<(), String> {
    let root = &plan.root;
    let decisions: BTreeMap<_, _> = plan
        .files
        .iter()
        .map(|row| (row.path.as_str(), row.choice))
        .collect();
    if decisions.values().any(|choice| *choice == Choice::Decide) {
        return Err("Resolve every difference before syncing.".into());
    }
    let dir = unix::root_directory_existing(root).map_err(msg)?;
    let _guard = unix::sync_lock(&dir).map_err(msg)?;
    let fresh = compare(root, remote, &plan.tree)?;
    if fresh.local != plan.local || fresh.fingerprints != plan.fingerprints {
        return Err(STALE.into());
    }
    if METADATA
        .iter()
        .any(|name| root.join(name).symlink_metadata().is_ok())
    {
        return Err("Existing Overleaf sync metadata needs review before connecting.".into());
    }
    // Build complete new journals in an isolated directory on the same volume.
    // Publishing the descriptor last keeps partial imports local on restart.
    unix::directory(&dir, Path::new(".tiptoptyp"), true).map_err(msg)?;
    let stage = tempfile::Builder::new()
        .prefix("link-")
        .tempdir_in(root.join(".tiptoptyp"))
        .map_err(msg)?;
    let scratch = stage.path();
    let options = StorageOptions {
        keep_local_copy: true,
        directory: Some(scratch.into()),
    };
    let _lease = StorageLease::prepare(project, &options, root)?;
    workspace_session::WorkspaceSession::new(project, profile).write(scratch, project)?;
    let mirror = Mirror::open(scratch)?;
    mirror.sync_tree(project, &plan.tree)?;
    for entry in plan
        .tree
        .entries()
        .iter()
        .filter(|e| e.kind != EntryKind::Folder)
    {
        let path = &entry.path;
        let (local, cloud) = &plan.fingerprints[path];
        let data = read_exact(remote, path, cloud.as_ref())?;
        if entry.kind == EntryKind::Doc {
            let mut document = Document::new(String::from_utf8(data).map_err(|_| STALE)?);
            if decisions.get(path.as_str()) == Some(&Choice::Local) {
                let source = String::from_utf8(read_exact(root, path, local.as_ref())?)
                    .map_err(|_| STALE)?;
                document.edit(source.clone(), false);
                document.queue_offline_save(&source);
            }
            mirror.sync_document(entry, &document)?;
        } else {
            mirror.sync_file(entry, &STANDARD.encode(data))?;
        }
    }
    let staged = unix::root_directory_existing(scratch).map_err(msg)?;
    let backup = PathBuf::from(".tiptoptyp").join(format!("before-link-{}", hex::encode(profile)));
    let mut moves = vec![];
    let mut transfer = |from_stage: bool, from: &Path, to: &Path| -> Result<(), String> {
        let src = if from_stage { &staged } else { &dir };
        unix::directory(&dir, to.parent().unwrap(), true).map_err(msg)?;
        unix::relocate(src, &dir, from, to).map_err(msg)?;
        moves.push((from_stage, from.to_owned(), to.to_owned()));
        Ok(())
    };
    let result = (|| {
        for row in &plan.files {
            let dest = Path::new(&row.path);
            if row.folder {
                if row.choice == Choice::Download {
                    unix::directory(&dir, dest, true).map_err(msg)?;
                }
                continue;
            }
            match row.choice {
                Choice::Upload | Choice::Local => continue,
                Choice::Remote | Choice::Both => {
                    let saved = if row.choice == Choice::Both {
                        let stem = dest.file_stem().and_then(|s| s.to_str()).ok_or(STALE)?;
                        let ext = dest
                            .extension()
                            .and_then(|s| s.to_str())
                            .map_or(String::new(), |s| format!(".{s}"));
                        dest.with_file_name(format!("{stem}-local{ext}"))
                    } else {
                        backup.join(dest)
                    };
                    transfer(false, dest, &saved)?;
                    let bytes = unix::read(&dir, &saved, MAX_FILE_BYTES).map_err(msg)?;
                    if row.local.as_ref() != Some(&digest(&bytes)) {
                        return Err(STALE.into());
                    }
                }
                Choice::Download => {}
                Choice::Decide => return Err(STALE.into()),
            }
            transfer(true, dest, dest)?;
        }
        for name in [METADATA[0], workspace_session::SESSION_PATH, MARKER] {
            transfer(true, Path::new(name), Path::new(name))?;
        }
        Ok(())
    })();
    if result.is_err() {
        for (from_stage, from, to) in moves.into_iter().rev() {
            // A concurrent edit must never be rolled back into a disposable folder.
            let target = if from_stage {
                backup.join("incomplete").join(from)
            } else {
                from
            };
            unix::directory(&dir, target.parent().unwrap(), true).map_err(msg)?;
            unix::relocate(&dir, &dir, &to, &target).map_err(msg)?;
        }
    }
    result
}
#[cfg(not(unix))]
pub(crate) fn apply(_: &Plan, _: &Path, _: &ProjectUrl, _: [u8; 16]) -> Result<(), String> {
    Err("Overleaf storage requires Unix.".into())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn review_stale_apply_forget_and_relink_preserve_both_working_copies() {
        let local = tempfile::tempdir().unwrap();
        let local = local.path().canonicalize().unwrap();
        let server = tempfile::tempdir().unwrap();
        let server = server.path().canonicalize().unwrap();
        let project =
            ProjectUrl::parse("https://www.overleaf.com/project/0123456789abcdef01234567").unwrap();
        let entries = [
            ("main.tex", EntryKind::Doc),
            ("figure.pdf", EntryKind::File),
            ("refs.bib", EntryKind::Doc),
        ];
        let tree = Tree::new(
            "Test".into(),
            None,
            entries
                .into_iter()
                .enumerate()
                .map(|(i, (name, kind))| Entry {
                    id: format!("{i:024x}"),
                    kind,
                    path: name.into(),
                })
                .collect(),
        )
        .unwrap();
        fs::write(server.join("main.tex"), "server").unwrap();
        fs::write(server.join("refs.bib"), "@article{key}").unwrap();
        fs::write(server.join("figure.pdf"), [0, 255]).unwrap();
        fs::write(local.join("main.tex"), "local").unwrap();
        fs::write(local.join("figure.pdf"), [0, 1]).unwrap();
        fs::write(local.join("notes.txt"), "mine").unwrap();
        let profile = workspace_session::new_profile_id();
        let mut plan = compare(&local, &server, &tree).unwrap();
        assert_eq!(plan.files.len(), 4);
        assert!(apply(&plan, &server, &project, profile).is_err());
        assert!(!local.join(".tiptoptyp").exists());
        for row in &mut plan.files {
            if row.choice == Choice::Decide {
                row.choice = if row.text {
                    Choice::Local
                } else {
                    Choice::Both
                };
            }
        }
        fs::write(server.join("main.tex"), "updated").unwrap();
        assert!(apply(&plan, &server, &project, profile).is_err());
        assert!(!local.join(MARKER).exists());
        fs::write(server.join("main.tex"), "server").unwrap();
        apply(&plan, &server, &project, profile).unwrap();
        assert_eq!(fs::read(local.join("figure-local.pdf")).unwrap(), [0, 1]);
        assert_eq!(fs::read(local.join("figure.pdf")).unwrap(), [0, 255]);
        assert_eq!(fs::read(local.join("main.tex")).unwrap(), b"local");
        assert_eq!(fs::read(local.join("notes.txt")).unwrap(), b"mine");
        let model = OfflineStore::load(&local, &project, 1).unwrap().unwrap();
        let doc = model.document(&format!("{:024x}", 0)).unwrap();
        assert!(doc.offline_save_queued());
        assert_eq!(doc.source(), "local");
        forget(&local, &project).unwrap();
        forget(&local, &project).unwrap();
        assert!(
            StoredProject::from_path(&local.join("main.tex"))
                .unwrap()
                .is_none()
        );
        assert!(OfflineStore::load(&local, &project, 1).unwrap().is_none());
        fs::write(server.join("main.tex"), "local").unwrap();
        let files = disk::scan(&local).unwrap();
        for _ in 0..2 {
            let repeat = compare(&local, &server, &tree).unwrap();
            assert!(repeat.files.iter().all(|f| f.choice == Choice::Upload));
            assert_eq!(repeat.files.len(), 2);
            apply(&repeat, &server, &project, profile).unwrap();
            let model = OfflineStore::load(&local, &project, 2).unwrap().unwrap();
            assert!(!model.has_unsynced());
            assert_eq!(disk::scan(&local).unwrap(), files);
            forget(&local, &project).unwrap();
        }
    }
}
