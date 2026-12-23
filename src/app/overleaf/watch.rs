//! Folder notifications are hints. Re-enumerate after the burst, then
//! compare with the same session's tree before admitting a batch.
use super::*;
use crate::overleaf::{MAX_FILE_BYTES, MAX_SOURCE_BYTES, disk};
const QUIET: Duration = Duration::from_millis(400);
#[derive(Default)]
pub(super) struct Watch {
    owner: Option<(u64, PathBuf)>,
    due: Option<Instant>,
    changed: BTreeSet<PathBuf>,
    // File metadata is a cheap fallback for coalesced/lost OS events. A
    // positive notification always wins, even when timestamps are identical.
    stamps: BTreeMap<String, Stamp>,
    job: LatestJob<(Tree, Scan)>,
}
type Stamp = (u64, Option<std::time::SystemTime>);
#[derive(Default)]
struct Scan {
    stamps: BTreeMap<String, Stamp>,
    additions: Vec<(String, EntryKind, Option<String>)>,
    edits: Vec<(Entry, String)>,
    warning: Option<String>,
    more: bool,
    deferred: BTreeSet<PathBuf>,
}
fn inspect(
    root: &Path,
    tree: &Tree,
    changed: &BTreeSet<PathBuf>,
    previous: &BTreeMap<String, Stamp>,
) -> Result<Scan, String> {
    let mut result = Scan::default();
    let mut budget = 16 * 1024 * 1024;
    let mut skipped = BTreeSet::<String>::new();
    for (path, folder) in disk::scan(root)? {
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", &path));
        let existing = tree.id_for_path(&path).and_then(|id| tree.entry(id));
        if let Some(entry) = existing
            && (entry.kind != EntryKind::Doc || folder)
        {
            continue;
        }
        if skipped.contains(parent) || files::validate_name(name).is_err() {
            result
                .warning
                .get_or_insert_with(|| format!("Unsupported Overleaf name: {path}"));
            skipped.insert(path);
            continue;
        }
        if folder {
            result.additions.push((path, EntryKind::Folder, None));
            continue;
        }
        let file = root.join(&path);
        let Ok(meta) = file.symlink_metadata() else {
            continue;
        };
        if !meta.is_file() || meta.len() > MAX_FILE_BYTES as u64 {
            result.warning.get_or_insert_with(|| {
                format!("{path} was not uploaded. Overleaf files must be at most 50 MiB.")
            });
            continue;
        }
        let stamp = (meta.len(), meta.modified().ok());
        result.stamps.insert(path.clone(), stamp);
        if existing.is_some() && !changed.contains(&file) && previous.get(&path) == Some(&stamp) {
            continue;
        }
        let document = meta.len() <= MAX_SOURCE_BYTES as u64
            && (existing.is_some()
                || file.extension().and_then(|s| s.to_str()).is_some_and(|s| {
                    matches!(
                        s.to_ascii_lowercase().as_str(),
                        "tex"
                            | "bib"
                            | "sty"
                            | "cls"
                            | "bst"
                            | "ltx"
                            | "txt"
                            | "md"
                            | "typ"
                            | "csv"
                            | "tikz"
                            | "def"
                            | "cfg"
                            | "bbx"
                            | "cbx"
                            | "lua"
                            | "dtx"
                            | "ins"
                            | "rnw"
                    )
                }));
        let source = if document {
            if budget < meta.len() as usize {
                if existing.is_some() {
                    result.deferred.insert(file);
                }
                result.more = true;
                continue;
            }
            let bytes = match disk::read(root, &path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    result.stamps.remove(&path);
                    result.warning.get_or_insert(error);
                    continue;
                }
            };
            String::from_utf8(bytes).ok().filter(|s| !s.contains('\0'))
        } else {
            None
        };
        if let Some(text) = &source {
            budget = budget.saturating_sub(text.len());
        }
        if let Some(entry) = existing {
            if let Some(source) = source {
                result.edits.push((entry.clone(), source));
            }
            continue;
        }
        result.additions.push((
            path,
            if source.is_some() {
                EntryKind::Doc
            } else {
                EntryKind::File
            },
            source,
        ));
    }
    Ok(result)
}

impl State {
    pub(in crate::app) fn folder_changed(&mut self, ctx: &egui::Context) {
        if self.connection.as_ref().is_some_and(|c| c.persistent()) {
            self.watch.due = Some(Instant::now() + QUIET);
            ctx.request_repaint_after(QUIET);
        }
    }
    // Scans can outlive the write that supersedes their bytes. Retire any
    // pending observation before the new recovery baseline becomes visible.
    pub(super) fn invalidate_folder_scan(&mut self, ctx: &egui::Context) {
        if self.watch.job.is_running() {
            self.folder_changed(ctx);
        }
    }

    pub(in crate::app) fn verify_folder(&mut self, ctx: &egui::Context) {
        if self.watch.due.is_none() && !self.watch.job.is_running() {
            self.folder_changed(ctx);
        }
    }

    pub(in crate::app) fn paths_changed(&mut self, paths: &[PathBuf], ctx: &egui::Context) {
        if let Some(c) = self.connection.as_ref().filter(|c| c.persistent())
            && paths.iter().any(|p| {
                p.strip_prefix(&c.root)
                    .is_ok_and(|rel| !rel.starts_with(".tiptoptyp") && !rel.starts_with(".git"))
            })
        {
            let remaining = crate::overleaf::MAX_ENTRIES.saturating_sub(self.watch.changed.len());
            self.watch.changed.extend(
                paths
                    .iter()
                    .filter(|path| path.starts_with(&c.root))
                    .take(remaining)
                    .cloned(),
            );
            self.folder_changed(ctx);
        }
    }
}
impl EditorApp {
    // Workspace adoption, including an empty or restored session, owns
    // observation. Opening a source tab is neither necessary nor sufficient.
    pub(super) fn observe_overleaf_workspace(&mut self) {
        if self.overleaf.connection.as_ref().is_some_and(|c| {
            c.persistent() && c.root == self.workspace_root && !self.overleaf.offline.departed
        }) && !self.workspace_service.observes(&self.workspace_root)
        {
            self.request_workspace_scan(self.workspace_root.clone());
        }
    }

    pub(super) fn poll_overleaf_folder(&mut self, ctx: &egui::Context) {
        let state = &mut self.overleaf;
        let Some(connection) = state
            .connection
            .as_ref()
            .filter(|c| c.persistent() && c.root == self.workspace_root && !state.offline.departed)
        else {
            state.watch = Watch::default();
            return;
        };
        if !matches!(&state.watch.owner,Some((epoch,root)) if *epoch==state.epoch&&*root==connection.root)
        {
            state.watch = Watch {
                owner: Some((state.epoch, connection.root.clone())),
                due: Some(Instant::now()),
                ..Default::default()
            };
        }
        if state.storage_job.is_running()
            || state.io.is_running()
            || state.tree_pending.is_some()
            || !state.queued.is_empty()
            || state.save.operation().is_some()
            || state.link.active()
        {
            return;
        }
        let Some(tree) = connection.model.tree() else {
            return;
        };
        match state.watch.job.poll() {
            LatestJobPoll::Pending => return,
            LatestJobPoll::Ready((scanned, _)) if scanned != *tree => {
                // A remote refresh, rename or local creation overtook this scan.
                // Never resurrect an old path as a new upload.
                state.folder_changed(ctx);
                return;
            }
            LatestJobPoll::Ready((_, mut scan)) if state.watch.due.is_none() => {
                state.watch.stamps = std::mem::take(&mut scan.stamps);
                state.watch.changed = std::mem::take(&mut scan.deferred);
                if scan.more {
                    state.folder_changed(ctx);
                }
                if let Err(error) = self.admit_overleaf_files(scan, ctx) {
                    self.overleaf.error = Some(error);
                }
                return;
            }
            LatestJobPoll::Failed(error) => {
                state.error = Some(error);
            }
            _ => {}
        }
        let Some(due) = state.watch.due else { return };
        let wait = due.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            ctx.request_repaint_after(wait);
            return;
        }
        state.watch.due = None;
        let root = connection.root.clone();
        let tree = tree.clone();
        let changed = state.watch.changed.clone();
        let stamps = std::mem::take(&mut state.watch.stamps);
        let project = connection.project.clone();
        let profile = state.mirror_profile();
        if let Err(error) =
            state
                .watch
                .job
                .start_and_repaint("Check Overleaf folder", ctx, move || {
                    disk::verify_binding(&root, &project, profile)?;
                    let scan = inspect(&root, &tree, &changed, &stamps)?;
                    Ok((tree, scan))
                })
        {
            state.error = Some(error);
        }
    }
    fn admit_overleaf_files(&mut self, mut scan: Scan, ctx: &egui::Context) -> Result<(), String> {
        if let Some(error) = scan.warning {
            self.overleaf.error = Some(error);
        }
        let state = &mut self.overleaf;
        let connection = state.connection.as_mut().unwrap();
        let Some(tree) = connection.model.tree() else {
            return Ok(());
        };
        scan.additions
            .retain(|(path, _, _)| tree.id_for_path(path).is_none());
        if !scan.additions.is_empty() {
            let entries = connection.model.stage_local(scan.additions)?;
            let tree = connection.model.tree().unwrap().clone();
            let snapshot = Arc::new(remote_snapshot(&connection.root, &tree));
            if let Some(workspace) = &mut state.workspace {
                workspace.apply_shared(snapshot);
            } else {
                state.workspace = Some(WorkspaceTree::from_shared(snapshot));
            }
            state.tree_pending = Some(tree);
            let count = entries.len();
            for entry in entries.into_iter().filter(|e| e.kind == EntryKind::Doc) {
                let source = state
                    .connection
                    .as_ref()
                    .unwrap()
                    .model
                    .document(&entry.id)
                    .unwrap()
                    .source()
                    .to_owned();
                if !source.is_empty() {
                    state.offline.saved_sources.insert(entry.id.clone(), source);
                }
                state.queue(MirrorWork {
                    checkpoint: true,
                    entry,
                    data: MirrorData::Document(String::new()),
                    save: None,
                });
            }
            self.report_action(
                NoticeKind::Info,
                format!(
                    "Queued {} for Overleaf",
                    count_label(count, "item", "items")
                ),
            );
            ctx.request_repaint();
        }
        for (entry, after) in scan.edits {
            let path = self.workspace_root.join(&entry.path);
            let open = self.source_tab_for_path(&path).is_some();
            let state = &mut self.overleaf;
            let Some(before) = state.offline.recovery_sources.get(&entry.id).cloned() else {
                continue;
            };
            if before == after || state.offline.disk_untrusted.contains(&entry.id) {
                continue;
            }
            let model = &mut state.connection.as_mut().unwrap().model;
            if model.tree().and_then(|tree| tree.entry(&entry.id)) != Some(&entry)
                || model
                    .document(&entry.id)
                    .is_none_or(|d| d.conflict().is_some() || d.source() != before)
            {
                continue;
            }
            if open {
                if state.save.active() || self.document_workflow.save_in_flight() {
                    self.overleaf.paths_changed(&[path], ctx);
                    continue;
                }
                if let Err(error) = self.update_overleaf_source(&path, &before, &after, ctx) {
                    // One modified tab cannot block the rest of the folder.
                    self.overleaf.error = Some(format!("{}: {error}", entry.path));
                }
            } else {
                model.set_draft(&entry.id, after.clone())?;
                model.record_offline_save(&entry.id, &after);
                state
                    .offline
                    .saved_sources
                    .insert(entry.id.clone(), after.clone());
                state.queue(MirrorWork {
                    checkpoint: true,
                    entry,
                    data: MirrorData::Document(after),
                    save: None,
                });
                ctx.request_repaint();
            }
        }
        Ok(())
    }
}
