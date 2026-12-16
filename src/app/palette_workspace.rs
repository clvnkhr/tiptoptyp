//! Named Explorer commands resolve against the workspace and row that opened the palette.
use super::overleaf::ProjectAction;
use super::*;
use crate::{explorer::ExplorerSection, overleaf::EntryKind, workspace::WorkspaceNodeKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Command {
    NewWorkspace,
    SyncWorkspace,
    ForgetSync,
    SetUpGit,
    ShowExplorer(ExplorerSection),
    ToggleReferencePanel,
    ReviewDiskChanges,
    Overleaf(ProjectAction),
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
    pub(super) const ALL: [Self; 31] = [
        Self::NewWorkspace,
        Self::SyncWorkspace,
        Self::ForgetSync,
        Self::SetUpGit,
        Self::ShowExplorer(ExplorerSection::Files),
        Self::ShowExplorer(ExplorerSection::Contents),
        Self::ShowExplorer(ExplorerSection::Subfiles),
        Self::ShowExplorer(ExplorerSection::Symbols),
        Self::ShowExplorer(ExplorerSection::Packages),
        Self::ShowExplorer(ExplorerSection::Tags),
        Self::ShowExplorer(ExplorerSection::References),
        Self::ToggleReferencePanel,
        Self::ReviewDiskChanges,
        Self::ShowExplorer(ExplorerSection::DrawSymbol),
        Self::Overleaf(ProjectAction::Refresh),
        Self::Overleaf(ProjectAction::Disconnect),
        Self::Overleaf(ProjectAction::Reconnect),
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
            Self::SyncWorkspace => (
                "overleaf_link",
                "Sync workspace with Overleaf…",
                "convert local folder link compare diff upload",
            ),
            Self::ForgetSync => (
                "overleaf_forget",
                "Forget Overleaf sync…",
                "unlink detach stop syncing keep local folder",
            ),
            Self::NewWorkspace => ("new", "New workspace…", "workspace folder create"),
            Self::SetUpGit => (
                "setup_git",
                "Set up Git…",
                "git repository github configure initialize local backup publish remote overleaf",
            ),
            Self::ShowExplorer(section) => match section {
                ExplorerSection::Files => (
                    "show_files",
                    "Show workspace files",
                    "explorer file tree folders project navigate",
                ),
                ExplorerSection::Contents => (
                    "show_outline",
                    "Show document outline",
                    "explorer contents table of contents toc headings sections chapters navigate",
                ),
                ExplorerSection::Subfiles => (
                    "show_subfiles",
                    "Show included files",
                    "explorer subfiles inputs imports dependencies latex typst",
                ),
                ExplorerSection::Symbols => (
                    "show_symbols",
                    "Show document symbols",
                    "explorer definitions functions macros commands navigate",
                ),
                ExplorerSection::Packages => (
                    "show_packages",
                    "Show packages used in this project",
                    "explorer imported libraries dependencies used packages",
                ),
                ExplorerSection::Tags => (
                    "show_labels",
                    "Show document labels",
                    "explorer tags equation theorem counters label numbering latex typst cross references",
                ),
                ExplorerSection::References => (
                    "show_references",
                    "Show document references",
                    r"explorer uses usages xref cross references ref eqref \ref \eqref",
                ),
                ExplorerSection::DrawSymbol => (
                    "draw_symbol",
                    "Draw a symbol",
                    "explorer handwriting handwritten math notation recognize detypify detexify insert",
                ),
                // Git and Undo History have their own menu and palette commands.
                ExplorerSection::Git | ExplorerSection::UndoHistory => {
                    unreachable!("section has a dedicated command")
                }
            },
            Self::ToggleReferencePanel => (
                "toggle_reference_panel",
                "Show or hide references at caret",
                "explorer ref eqref label toggle usages cross reference",
            ),
            Self::ReviewDiskChanges => (
                "review_disk_changes",
                "Review changes on disk…",
                "external modified conflict merge diff file save reload overwrite",
            ),
            Self::Overleaf(ProjectAction::Refresh) => (
                "overleaf_refresh",
                "Refresh Overleaf project",
                "reload sync update remote online synchronize cloud files",
            ),
            Self::Overleaf(ProjectAction::Disconnect) => (
                "overleaf_disconnect",
                "Disconnect from Overleaf",
                "local copy disconnected store edit without internet",
            ),
            Self::Overleaf(ProjectAction::Reconnect) => (
                "overleaf_reconnect",
                "Reconnect to Overleaf project",
                "resume sync login sign in online restore connection local copy",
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
    document: Option<DocumentKey>,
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
            document: app.tabs.active_id().map(|_| app.document().key()),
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
            C::SyncWorkspace | C::ForgetSync => {
                return app.link_unavailable(command == C::ForgetSync);
            }
            C::SetUpGit => {
                return (app.git.operation_busy()
                    || app.git_setup.visible()
                    || app.overleaf_local_copy_pending())
                .then_some("Finish the current Git or Overleaf operation.");
            }
            C::NewFile => return self.mutation_unavailable(app),
            C::ToggleReferencePanel | C::ReviewDiskChanges => {
                if self.document != app.tabs.active_id().map(|_| app.document().key()) {
                    return Some("Reopen the palette for the current document.");
                }
                return match command {
                    C::ToggleReferencePanel => (app.document().kind() != DocumentKind::Tex)
                        .then_some("Open a TeX document."),
                    C::ReviewDiskChanges => {
                        (!app.disk_review_available()).then_some("Open a saved local source file.")
                    }
                    _ => unreachable!(),
                };
            }
            C::ShowExplorer(section) => {
                return (section == ExplorerSection::DrawSymbol && app.source_edit_blocked())
                    .then_some("Open an editable document to insert a symbol.");
            }
            C::Overleaf(action) => {
                return if self.remote_epoch.is_some() {
                    app.overleaf.project_action_unavailable(action)
                } else {
                    Some("Open an Overleaf project in this workspace.")
                };
            }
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
            C::OpenInNewWindow => selected.file(),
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
            C::CopyPath | C::Reveal | C::CopyRelativePath => true,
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
            C::SyncWorkspace | C::ForgetSync => {
                app.choose_workspace_sync(command == C::ForgetSync, context);
                return None;
            }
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
            C::ShowExplorer(section) => {
                app.explorer.reveal_section(section);
                app.report_action(
                    NoticeKind::Info,
                    format!("Opened {} in Explorer", section.title()),
                );
                context.request_repaint();
                return None;
            }
            C::ToggleReferencePanel => {
                app.toggle_reference_at_caret(context);
                return None;
            }
            C::ReviewDiskChanges => {
                app.review_changes_on_disk(context);
                return None;
            }
            C::Overleaf(action) => {
                app.run_overleaf_project_action(action, context);
                return None;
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
    fn reveal_labels_opens_a_hidden_explorer_without_a_file_selection() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root);
        app.explorer.hide();
        assert!(app.explorer.selected_path().is_none());

        let command = Command::ShowExplorer(ExplorerSection::Tags);
        for _ in 0..2 {
            let origin = Origin::capture(&app);
            assert_eq!(origin.unavailable(&app, command), None);
            assert!(origin.execute(&mut app, command, &context).is_none());
            assert!(app.explorer.panel_visible());
            assert_eq!(
                app.explorer.maximized_section(false),
                Some(ExplorerSection::Tags)
            );
            assert_eq!(app.explorer.focused_section(), Some(ExplorerSection::Tags));
        }
    }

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
