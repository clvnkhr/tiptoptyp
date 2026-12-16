//! Only explicitly dropped documents enter the creation queue. Scanning an
//! arbitrary workspace would also upload generated files and private metadata.
use super::*;

fn read_drop(directory: &Path, paths: Vec<PathBuf>) -> Result<Vec<(PathBuf, String)>, String> {
    use std::io::Read;
    const LIMIT: usize = crate::overleaf::MAX_SOURCE_BYTES;
    if paths.len() > 128 {
        return Err("Drop up to 128 documents at a time.".into());
    }
    let mut remaining = MAX_PENDING_BYTES;
    paths
        .into_iter()
        .map(|path| {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or("Choose a named document.")?;
            validate_name(name)?;
            let invalid =
                || format!("Drop UTF-8 text files up to 4 MiB. Use Overleaf to upload {name}.");
            let metadata = path.symlink_metadata().map_err(|_| invalid())?;
            if !metadata.is_file() || metadata.len() > LIMIT.min(remaining) as u64 {
                return Err(invalid());
            }
            let mut options = fs::OpenOptions::new();
            options.read(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK);
            }
            let file = options.open(&path).map_err(|_| invalid())?;
            if !file.metadata().is_ok_and(|m| m.is_file()) {
                return Err(invalid());
            }
            let mut text = String::new();
            file.take(LIMIT.min(remaining) as u64 + 1)
                .read_to_string(&mut text)
                .map_err(|_| invalid())?;
            if text.len() > LIMIT.min(remaining) || text.contains('\0') {
                return Err(invalid());
            }
            remaining -= text.len();
            Ok((directory.join(name), text))
        })
        .collect()
}

impl EditorApp {
    pub(in crate::app) fn import_overleaf_files(
        &mut self,
        directory: PathBuf,
        paths: Vec<PathBuf>,
        ctx: &egui::Context,
    ) {
        let Some(profile) = self
            .overleaf
            .mirror_profile()
            .filter(|_| self.overleaf_persistent_path(&directory))
        else {
            self.show_file_error("Keep a local copy to import text files here.".into());
            return;
        };
        let workspace = self.workspace_root.clone();
        if let Err(error) =
            self.file_import
                .start_and_repaint("Overleaf document import", ctx, move || {
                    let documents = read_drop(&directory, paths)?;
                    Ok(FileImportResult {
                        workspace,
                        message: format!("Read {} documents", documents.len()),
                        imported: Vec::new(),
                        warning: None,
                        follow_up: Some(workspace_actions::FileFollowUp::Overleaf {
                            profile,
                            documents,
                        }),
                    })
                })
        {
            self.show_file_error(error);
        }
    }

    pub(in crate::app) fn finish_overleaf_import(
        &mut self,
        profile: [u8; 16],
        documents: Vec<(PathBuf, String)>,
        ctx: &egui::Context,
    ) {
        if self.overleaf.mirror_profile() != Some(profile) {
            self.show_file_error(
                "The Overleaf workspace changed. Drop the documents again.".into(),
            );
            return;
        }
        let mut errors = Vec::new();
        let mut accepted = 0;
        for (path, source) in documents {
            match self.create_overleaf_local_entry(&path, Some(source), false) {
                Ok(()) => {
                    self.explorer.select_path(path);
                    accepted += 1;
                }
                Err(error) => errors.push(error),
            }
        }
        if errors.is_empty() {
            self.report_action(
                NoticeKind::Info,
                format!(
                    "Importing {} into the working copy",
                    count_label(accepted, "document", "documents")
                ),
            );
        } else {
            self.show_file_error(errors.join("\n"));
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drops_only_read_explicit_regular_text_and_never_write_to_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("project");
        let path = dir.path().join("refs.bib");
        fs::write(&path, "@article{test}").unwrap();
        assert_eq!(
            read_drop(&target, vec![path.clone()]).unwrap(),
            vec![(target.join("refs.bib"), "@article{test}".to_owned())]
        );
        fs::write(&path, b"\0\xff").unwrap();
        assert!(read_drop(&target, vec![path]).is_err());
        assert!(read_drop(&target, vec![dir.path().into()]).is_err());
        assert!(!target.exists());
    }
}
