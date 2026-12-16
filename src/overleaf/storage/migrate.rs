//! Lift an owned, linked project into the user's chosen directory on the
//! storage worker. Never merge two directory trees or replace an existing file.
//! Moving the descriptor last makes an interrupted lift safe to resume.
use super::*;
use crate::overleaf::workspace_session::{LINK_PATH, linked_project};
use mirror::unix;

pub(super) fn prepare(base: &Path, project: &ProjectUrl) -> Result<(), String> {
    let Some(linked) = linked_project(base)? else {
        return Ok(());
    };
    if linked.project != *project {
        return Err("This folder already stores a different Overleaf project.".into());
    }
    let parent = unix::root_directory_existing(base).map_err(message)?;
    let _guard = unix::sync_lock(&parent).map_err(message)?;
    if let Some(marker) = read_marker(&parent).map_err(message)? {
        if marker.project()? != *project || !marker.persistent {
            return Err("This workspace already belongs to another project.".into());
        }
        return unix::remove(&parent, Path::new(LINK_PATH)).map_err(message);
    }
    let source = unix::root_directory_existing(&linked.root).map_err(message)?;
    let _source_guard = unix::sync_lock(&source).map_err(message)?;
    let marker = read_marker(&source)
        .map_err(message)?
        .ok_or("The saved project descriptor is missing.")?;
    if marker.project()? != *project || !marker.persistent {
        return Err("The saved project does not match this workspace.".into());
    }
    let mut paths = Vec::new();
    let mut collect = |folder: &str| -> Result<(), String> {
        for item in fs::read_dir(linked.root.join(folder)).map_err(message)? {
            let item = item.map_err(message)?;
            let path = Path::new(folder).join(item.file_name());
            if matches!(
                path.to_str(),
                Some(".tiptoptyp" | MARKER | ".tiptoptyp/overleaf-sync.lock")
            ) {
                continue;
            }
            match base.join(&path).symlink_metadata() {
                Err(e) if e.kind() == io::ErrorKind::NotFound => paths.push(path),
                Err(e) => return Err(message(e)),
                Ok(_)
                    if path.starts_with(".tiptoptyp")
                        && !item.file_name().to_string_lossy().starts_with("overleaf") =>
                {
                    continue;
                }
                Ok(_) => {
                    return Err(format!(
                        "Both folders contain {}. Move one copy aside before reopening the Overleaf workspace. No files were replaced.",
                        path.display()
                    ));
                }
            }
        }
        Ok(())
    };
    collect("")?;
    collect(".tiptoptyp")?;
    paths.push(PathBuf::from(MARKER));
    for (index, path) in paths.iter().enumerate() {
        if let Err(error) = unix::relocate(&source, &parent, path, path) {
            for moved in paths[..index].iter().rev() {
                unix::relocate(&parent, &source, moved, moved).map_err(message)?;
            }
            return Err(message(error));
        }
    }
    // Retain the former lock and any duplicate app caches under .tiptoptyp.
    let name = linked
        .root
        .file_name()
        .ok_or("Invalid project directory.")?;
    let archived = Path::new(".tiptoptyp").join(name);
    unix::relocate(&parent, &parent, Path::new(name), &archived).map_err(message)?;
    unix::remove(&parent, Path::new(LINK_PATH)).map_err(message)
}

fn message(error: io::Error) -> String {
    format!("Could not move the saved Overleaf project into the workspace: {error}")
}
