//! Named Explorer commands resolve against the workspace and row that opened the palette.
use super::*;
use crate::{overleaf::EntryKind, workspace::WorkspaceNodeKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Command {
    NewWorkspace,
    SetUpGit,
    NewFile,
    Open,
    OpenInNewWindow,
    UseForPreview,
    NewFileAtSelection,
    NewFolderAtSelection,
    Duplicate,
    Rename,
    Move,
    Delete,
    CopyName,
    CopyPath,
    CopyRelativePath,
    Reveal,
}

impl Command {
    pub(super) const ALL: [Self; 16] = [
        Self::NewWorkspace,
        Self::SetUpGit,
        Self::NewFile,
        Self::Open,
        Self::OpenInNewWindow,
        Self::UseForPreview,
        Self::NewFileAtSelection,
        Self::NewFolderAtSelection,
        Self::Duplicate,
        Self::Rename,
        Self::Move,
        Self::Delete,
        Self::CopyName,
        Self::CopyPath,
        Self::CopyRelativePath,
        Self::Reveal,
    ];

    pub(super) fn metadata(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::NewWorkspace => ("new", "New workspace…", "workspace folder create"),
            Self::SetUpGit => (
                "setup_git",
                "Set up Git…",
                "git repository github configure initialize",
            ),
            Self::NewFile => ("new_file", "New workspace file…", "create file folder"),
            Self::Open => (
                "open_selection",
                "Open selected workspace file",
                "explorer open",
            ),
            Self::OpenInNewWindow => (
                "open_selection_new_window",
                "Open selected file in new window",
                "explorer open",
            ),
            Self::UseForPreview => (
                "use_selection_for_preview",
                "Use selected file for preview",
                "explorer build pin",
            ),
            Self::NewFileAtSelection => (
                "new_file_at_selection",
                "New file at Explorer selection…",
                "create file next to folder",
            ),
            Self::NewFolderAtSelection => (
                "new_folder_at_selection",
                "New Overleaf folder at Explorer selection…",
                "create folder directory",
            ),
            Self::Duplicate => (
                "duplicate_selection",
                "Duplicate selected workspace entry…",
                "duplicate copy explorer",
            ),
            Self::Rename => (
                "rename_selection",
                "Rename selected workspace entry…",
                "rename explorer",
            ),
            Self::Move => (
                "move_selection",
                "Move selected Overleaf entry…",
                "move explorer",
            ),
            Self::Delete => (
                "delete_selection",
                "Delete selected workspace entry…",
                "remove delete explorer",
            ),
            Self::CopyName => (
                "copy_selection_name",
                "Copy selected file name",
                "copy filename explorer",
            ),
            Self::CopyPath => (
                "copy_selection_path",
                "Copy selected absolute path",
                "copy full path explorer",
            ),
            Self::CopyRelativePath => (
                "copy_selection_relative_path",
                "Copy selected relative path",
                "copy path explorer",
            ),
            Self::Reveal => (
                "reveal_selection",
                "Reveal selected entry in file manager",
                "finder explorer reveal",
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SelectionKind {
    Local(WorkspaceNodeKind),
    Overleaf(EntryKind),
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Selection {
    path: PathBuf,
    kind: SelectionKind,
}

impl Selection {
    fn capture(app: &EditorApp, root: &Path, remote: bool) -> Option<Self> {
        let path = app.explorer.selected_path()?.to_path_buf();
        let relative = path.strip_prefix(root).ok()?;
        let kind = if remote {
            SelectionKind::Overleaf(app.overleaf_entry(&path)?.kind)
        } else {
            let tree = app.workspace.as_ref().filter(|tree| tree.root() == root)?;
            SelectionKind::Local(tree.shared_snapshot().find(relative)?.kind)
        };
        Some(Self { path, kind })
    }

    fn file(&self) -> bool {
        matches!(
            self.kind,
            SelectionKind::Local(WorkspaceNodeKind::File)
                | SelectionKind::Overleaf(EntryKind::Doc | EntryKind::File)
        )
    }

    fn local(&self) -> bool {
        matches!(self.kind, SelectionKind::Local(_))
    }

    fn directory(&self) -> &Path {
        if self.file() {
            self.path.parent().unwrap_or(&self.path)
        } else {
            &self.path
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Origin {
    root: PathBuf,
    remote_epoch: Option<u64>,
    selection: Option<Selection>,
}

impl Origin {
    pub(super) fn capture(app: &EditorApp) -> Self {
        let root = app.workspace_root.clone();
        let remote_epoch = app.overleaf_explorer_epoch();
        let selection = Selection::capture(app, &root, remote_epoch.is_some());
        Self {
            root,
            remote_epoch,
            selection,
        }
    }

    fn workspace_current(&self, app: &EditorApp) -> bool {
        self.root == app.workspace_root && self.remote_epoch == app.overleaf_explorer_epoch()
    }

    pub(super) fn unavailable(&self, app: &EditorApp, command: Command) -> Option<&'static str> {
        use Command as C;
        if !self.workspace_current(app) || app.document_flow_busy() || app.process_close_pending() {
            return Some("Finish the current workspace operation and reopen the palette.");
        }
        match command {
            C::NewWorkspace => return None,
            C::SetUpGit => {
                return (app.git.operation_busy()
                    || app.git_setup.visible()
                    || app.overleaf_local_copy_pending())
                .then_some("Finish the current Git or Overleaf operation.");
            }
            C::NewFile => return self.mutation_unavailable(app),
            _ => {}
        }
        let Some(selected) = self
            .selection
            .as_ref()
            .filter(|selected| app.explorer.selected_path() == Some(selected.path.as_path()))
        else {
            return Some("Select a file or folder in Explorer.");
        };
        let supported = match command {
            C::Open | C::CopyName => selected.file(),
            C::OpenInNewWindow => selected.file() && selected.local(),
            C::UseForPreview => {
                selected.file()
                    && LanguageSupport::path_can_build(&selected.path)
                    && app.designated_preview_path().as_ref() != Some(&selected.path)
            }
            C::NewFileAtSelection => !matches!(
                selected.kind,
                SelectionKind::Local(WorkspaceNodeKind::Symlink)
            ),
            C::NewFolderAtSelection | C::Move => !selected.local(),
            C::Duplicate => matches!(
                selected.kind,
                SelectionKind::Local(WorkspaceNodeKind::Directory | WorkspaceNodeKind::File)
                    | SelectionKind::Overleaf(EntryKind::Doc)
            ),
            C::Rename | C::Delete => selected.file() || !selected.local(),
            C::CopyPath | C::Reveal => selected.local(),
            C::CopyRelativePath => true,
            _ => unreachable!("global workspace commands were handled earlier"),
        };
        if !supported {
            return Some("This action is unavailable for the selected entry.");
        }
        if matches!(
            command,
            C::NewFileAtSelection
                | C::NewFolderAtSelection
                | C::Duplicate
                | C::Rename
                | C::Move
                | C::Delete
        ) {
            return self.mutation_unavailable(app);
        }
        None
    }

    fn mutation_unavailable(&self, app: &EditorApp) -> Option<&'static str> {
        if self.remote_epoch.is_some() && !app.overleaf_files_writable() {
            Some("Wait for an editable Overleaf project to finish syncing.")
        } else if app.file_import.is_running() || app.overleaf_file_operation_pending() {
            Some("Finish the current file operation.")
        } else {
            None
        }
    }

    pub(super) fn execute(
        self,
        app: &mut EditorApp,
        command: Command,
        context: &egui::Context,
    ) -> Option<WorkspaceMenuAction> {
        use Command as C;
        use WorkspaceMenuAction as A;
        if self.unavailable(app, command).is_some() {
            return None;
        }
        match command {
            C::NewWorkspace => {
                app.open_workspace_chooser();
                app.begin_workspace_creation();
                ChildViewHost::request_focus_on_show(context, workspace_creation::SALT);
                return None;
            }
            C::SetUpGit => {
                app.begin_git_setup(context);
                return None;
            }
            C::NewFile => {
                return Some(A::NewFile {
                    directory: self.root,
                    tex: false,
                });
            }
            _ => {}
        }
        let selected = self.selection?;
        if Selection::capture(app, &self.root, self.remote_epoch.is_some()).as_ref()
            != Some(&selected)
        {
            return None;
        }
        let path = selected.path.clone();
        let local = selected.local();
        use overleaf::files::Action as Remote;
        Some(match command {
            C::Open => A::Open(path),
            C::OpenInNewWindow => A::OpenInNewWindow(path),
            C::UseForPreview => A::TogglePreview(path),
            C::NewFileAtSelection => A::NewFile {
                directory: selected.directory().to_owned(),
                tex: selected.file() && crate::document::is_tex_path(&path),
            },
            C::NewFolderAtSelection => {
                A::Overleaf(Remote::NewFolder(selected.directory().to_owned()))
            }
            C::Duplicate => A::Duplicate(path),
            C::Rename if local => A::Rename(path),
            C::Rename => A::Overleaf(Remote::Rename(path)),
            C::Move => A::Overleaf(Remote::Move(path)),
            C::Delete => A::Delete(path),
            C::CopyName | C::CopyPath | C::CopyRelativePath => A::Copy {
                path,
                kind: match command {
                    C::CopyName => WorkspaceCopyKind::FileName,
                    C::CopyPath => WorkspaceCopyKind::FilePath,
                    _ => WorkspaceCopyKind::RelativePath,
                },
            },
            C::Reveal => A::Reveal(path),
            _ => unreachable!("global workspace commands were handled earlier"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_workspace_file_cannot_be_retargeted_after_opening_the_palette() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let first = root.join("first.typ");
        let second = root.join("second.typ");
        std::fs::write(&first, "= First").unwrap();
        std::fs::write(&second, "= Second").unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.clone());
        app.workspace = Some(WorkspaceTree::from_snapshot(
            crate::workspace::WorkspaceSnapshot::scan(&root).unwrap(),
        ));
        app.explorer.select_path(first.clone());
        let origin = Origin::capture(&app);
        assert!(matches!(
            origin.clone().execute(&mut app, Command::Open, &context),
            Some(WorkspaceMenuAction::Open(path)) if path == first
        ));

        app.explorer.select_path(second);
        assert!(
            origin
                .clone()
                .execute(&mut app, Command::Delete, &context)
                .is_none()
        );

        app.explorer.select_path(first);
        app.workspace_root = root.join("another-workspace");
        assert!(origin.execute(&mut app, Command::Open, &context).is_none());
    }
}
