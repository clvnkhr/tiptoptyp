use super::*;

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
            self.show_file_error("Keep a local copy to import files here.".into());
            return;
        };
        let connection = self.overleaf.connection.as_ref().unwrap();
        if connection.root != self.workspace_root || self.overleaf.offline.departed {
            self.show_file_error("The Overleaf workspace changed. Drop the files again.".into());
            return;
        }
        let project = connection.project.clone();
        let workspace = connection.root.clone();
        if let Err(error) =
            self.file_import
                .start_and_repaint("Overleaf document import", ctx, move || {
                    crate::overleaf::disk::verify_binding(&workspace, &project, Some(profile))?;
                    let paths = crate::overleaf::disk::copy_drop(&workspace, &directory, paths)?;
                    Ok(FileImportResult {
                        workspace,
                        message: format!("Imported {} items", paths.len()),
                        imported: Vec::new(),
                        warning: None,
                        follow_up: Some(workspace_actions::FileFollowUp::Overleaf {
                            profile,
                            paths,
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
        paths: Vec<PathBuf>,
        ctx: &egui::Context,
    ) {
        if self.overleaf.mirror_profile() != Some(profile) {
            self.show_file_error(
                "The Overleaf workspace changed. Drop the documents again.".into(),
            );
            return;
        }
        if let Some(path) = paths.last() {
            self.explorer.select_path(path.clone());
        }
        self.overleaf.folder_changed(ctx);
        self.report_action(
            NoticeKind::Info,
            format!(
                "Added {} to the working copy",
                count_label(paths.len(), "item", "items")
            ),
        );
    }
}
