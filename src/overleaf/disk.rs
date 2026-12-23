//! Working folder input. Never follow links or send editor state, build
//! products or ignored files. Read through retained directory handles.
#[cfg(unix)]
use super::mirror::unix;
use super::*;
use std::fs;
pub(crate) fn read(root: &Path, path: &str) -> Result<Vec<u8>, String> {
    let relative = validate_path(path)?;
    #[cfg(unix)]
    return unix::root_directory_existing(root)
        .and_then(|dir| unix::read(&dir, &relative, MAX_FILE_BYTES))
        .map_err(|e| format!("Cannot read {path} for Overleaf (50 MiB maximum): {e}"));
    #[cfg(not(unix))]
    {
        let _ = (root, relative);
        Err("Overleaf storage requires Unix.".into())
    }
}

/// Revalidate the folder at the effect boundary. Another window may have
/// detached the workspace or a different drive may now occupy its old path.
pub(crate) fn verify_binding(
    root: &Path,
    project: &ProjectUrl,
    profile: Option<[u8; 16]>,
) -> Result<(), String> {
    if StoredProject::from_path(root)?
        .is_some_and(|p| p.persistent && p.root == root && p.project == *project)
        && workspace_session::WorkspaceSession::load(root, project)?
            .is_some_and(|s| Some(s.profile_id) == profile)
    {
        Ok(())
    } else {
        Err("The Overleaf link changed. Reopen the working folder before syncing.".into())
    }
}

fn excluded(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return true;
    };
    let name = name.to_ascii_lowercase();
    if name.starts_with('.')
        || name.starts_with('~')
        || name.ends_with('~')
        || name.starts_with("ttt-upload-")
        || name.ends_with(".app")
        || name.ends_with(".dsym")
        || matches!(
            name.as_str(),
            "target" | "node_modules" | "__pycache__" | "id_rsa" | "id_ed25519"
        )
    {
        return true;
    }
    if [
        ".aux",
        ".log",
        ".fls",
        ".fdb_latexmk",
        ".synctex",
        ".synctex.gz",
        ".bcf",
        ".bbl",
        ".blg",
        ".out",
        ".toc",
        ".lof",
        ".lot",
        ".run.xml",
        ".nav",
        ".snm",
        ".vrb",
        ".swp",
        ".tmp",
        ".part",
        ".crdownload",
        ".pem",
        ".key",
        ".p12",
    ]
    .iter()
    .any(|s| name.ends_with(s))
    {
        return true;
    }
    name.ends_with(".pdf")
        && ["tex", "typ", "md"]
            .iter()
            .any(|ext| path.with_extension(ext).is_file())
}
pub(crate) type Listing = BTreeMap<String, bool>; // true for a directory
pub(crate) fn scan(root: &Path) -> Result<Listing, String> {
    let mut files = Listing::new();
    walk(root, root, 0, &mut files)?;
    if !files.is_empty()
        && (root.join(".git").exists()
            || root.join(".gitignore").exists()
            || files
                .iter()
                .any(|(p, dir)| *dir && root.join(p).join(".gitignore").exists()))
    {
        exclude_ignored(root, &mut files)?;
    }
    Ok(files)
}
fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Listing) -> Result<(), String> {
    if depth > 64 {
        return Err("Overleaf folders can be at most 64 levels deep.".into());
    }
    #[cfg(unix)]
    unix::root_directory_existing(dir).map_err(|e| e.to_string())?;
    for item in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let item = item.map_err(|e| e.to_string())?;
        let path = item.path();
        let ty = item.file_type().map_err(|e| e.to_string())?;
        if !(ty.is_file() || ty.is_dir())
            || excluded(&path)
            || ty.is_dir() && path.join(".git").exists()
        {
            continue;
        }
        let Some(relative) = path.strip_prefix(root).ok().and_then(|s| s.to_str()) else {
            continue;
        };
        validate_path(relative)?;
        if out.len() >= MAX_ENTRIES {
            return Err("Too many files to sync with Overleaf.".into());
        }
        out.insert(relative.to_owned(), ty.is_dir());
        if ty.is_dir() {
            walk(root, &path, depth + 1, out)?
        }
    }
    Ok(())
}

// Use Git's own nested ignore rules. Run against a disposable empty index
// for ordinary folders with an ignore file. Never change the user's repo.
fn exclude_ignored(root: &Path, files: &mut Listing) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let err = |e: std::io::Error| format!("Could not verify ignored files for Overleaf: {e}");
    let mut cmd = Command::new("git");
    cmd.current_dir(root).args(["-c", "core.fsmonitor=false"]);
    let temp;
    if !root.join(".git").exists() {
        temp = tempfile::tempdir().map_err(err)?;
        if !Command::new("git")
            .args(["init", "-q", "--bare"])
            .arg(temp.path())
            .output()
            .map_err(err)?
            .status
            .success()
        {
            return Err("Cannot check ignored files.".into());
        }
        cmd.env("GIT_DIR", temp.path()).env("GIT_WORK_TREE", root);
    }
    let mut child = cmd
        .args(["check-ignore", "-z", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(err)?;
    let input = child.stdin.take().unwrap();
    let output = std::thread::scope(|s| {
        let items = &*files;
        let writer = s.spawn(move || {
            let mut stream = std::io::BufWriter::new(input);
            for (path, folder) in items.iter() {
                write!(stream, "{}{}\0", path, if *folder { "/" } else { "" })?;
            }
            stream.flush()
        });
        let result = child.wait_with_output();
        writer.join().unwrap()?;
        result
    })
    .map_err(err)?;
    if !matches!(output.status.code(), Some(0 | 1)) {
        return Err("Git could not check ignore rules. Overleaf uploads paused.".into());
    }
    for path in output.stdout.split(|b| *b == 0) {
        if let Ok(path) = std::str::from_utf8(path) {
            files.remove(path.trim_end_matches('/'));
        }
    }
    Ok(())
}

#[cfg(unix)]
pub(crate) fn copy_drop(
    root: &Path,
    directory: &Path,
    paths: Vec<PathBuf>,
) -> Result<Vec<PathBuf>, String> {
    let dir = unix::root_directory_existing(root).map_err(|e| e.to_string())?;
    let dest = directory
        .strip_prefix(root)
        .map_err(|_| "Drop files inside the project.")?;
    let mut imported = vec![];
    for path in paths {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Drop a named file or folder.")?;
        let target = dest.join(name);
        validate_path(target.to_str().ok_or("Use UTF-8 names.")?)?;
        if excluded(&path)
            || path
                .symlink_metadata()
                .map_err(|e| e.to_string())?
                .is_symlink()
        {
            return Err(format!("{name} is a link or an excluded file."));
        }
        if root.join(&target).symlink_metadata().is_ok() {
            return Err(format!("{name} already exists."));
        }
        unix::directory(&dir, Path::new(".tiptoptyp"), true).map_err(|e| e.to_string())?;
        let staging = tempfile::Builder::new()
            .prefix("import-")
            .tempdir_in(root.join(".tiptoptyp"))
            .map_err(|e| e.to_string())?;
        let stage = staging.path().strip_prefix(root).unwrap().join("item");
        let result = (|| -> Result<(), String> {
            if path.is_dir() {
                if root.starts_with(&path) || path.join(".git").exists() {
                    return Err("Drop project files, not a workspace or repository.".into());
                }
                let entries = scan(&path)?;
                unix::directory(&dir, &stage, true).map_err(|e| e.to_string())?;
                for (relative, folder) in entries {
                    let to = stage.join(&relative);
                    if folder {
                        unix::directory(&dir, &to, true).map_err(|e| e.to_string())?;
                    } else {
                        unix::write(&dir, &to, &read(&path, &relative)?)
                            .map_err(|e| e.to_string())?;
                    }
                }
            } else {
                unix::write(&dir, &stage, &read(path.parent().unwrap(), name)?)
                    .map_err(|e| e.to_string())?;
            }
            unix::relocate(&dir, &dir, &stage, &target)
                .map_err(|e| format!("Could not import {name}: {e}"))
        })();
        result?;
        imported.push(root.join(target));
    }
    Ok(imported)
}
#[cfg(not(unix))]
pub(crate) fn copy_drop(_: &Path, _: &Path, _: Vec<PathBuf>) -> Result<Vec<PathBuf>, String> {
    Err("Overleaf storage requires Unix.".into())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn drops_and_finder_share_the_safe_file_set() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        let project = base.join("paper");
        let folder = base.join("figures");
        fs::create_dir(&folder).unwrap();
        fs::create_dir(&project).unwrap();
        fs::write(folder.join("image.pdf"), [0, 255, 22]).unwrap();
        fs::write(folder.join("new.bib"), "ref").unwrap();
        fs::write(folder.join("paper.aux"), "ignored").unwrap();
        fs::write(folder.join(".env"), "private").unwrap();
        std::os::unix::fs::symlink(folder.join("new.bib"), folder.join("alias")).unwrap();
        copy_drop(&project, &project, vec![folder.clone()]).unwrap();
        assert_eq!(
            read(&project, "figures/image.pdf").unwrap(),
            vec![0, 255, 22]
        );
        assert!(copy_drop(&project, &project, vec![folder]).is_err());
        fs::write(project.join(".gitignore"), "*.secret\nprivate/\n").unwrap();
        fs::write(project.join("credentials.secret"), "ignored").unwrap();
        fs::create_dir(project.join("private")).unwrap();
        fs::write(project.join("private/data.txt"), "ignored").unwrap();
        let names = scan(&project).unwrap().into_keys().collect::<Vec<_>>();
        assert_eq!(names, ["figures", "figures/image.pdf", "figures/new.bib"]);
    }
}
