//! A pending link owns an isolated, read-only view of the remote project.
//! Local files and saved routing stay unchanged until the review is accepted.
use super::*;
use crate::{
    git::editor::{document_diff::DocumentDiff, full_view},
    overleaf::{
        StorageLease,
        link::{self, Choice, Plan},
    },
};
#[derive(Default)]
pub(super) enum Flow {
    #[default]
    Idle,
    Download(PathBuf),
    Compare(LatestJob<Plan>),
    Review(Box<Review>),
    ConfirmForget,
    Committing(ExclusiveJob<Done>),
    Failed(String),
}
pub(super) struct Done {
    root: PathBuf,
    project: ProjectUrl,
    forget: bool,
}
impl OperationSummary for Done {
    fn completion_summary(&self) -> String {
        "Updated Overleaf sync".into()
    }
}
impl Flow {
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn phase(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Download(_) => "downloading",
            Self::Compare(_) => "comparing",
            Self::Review(_) => "review",
            Self::ConfirmForget => "forget",
            Self::Committing(_) => "committing",
            Self::Failed(_) => "failed",
        }
    }
    pub(super) fn active(&self) -> bool {
        !matches!(self, Self::Idle)
    }
    pub(super) fn committing(&self) -> bool {
        matches!(self, Self::Committing(_))
    }
}
pub(super) struct Review {
    plan: Plan,
    selected: usize,
    shown: Option<usize>,
    diff: LatestJob<DocumentDiff>,
    comparison: Option<DocumentDiff>,
    error: Option<String>,
}
fn observe(name: &str, response: &egui::Response) {
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe(name, response);
    let _ = (name, response);
}
impl Review {
    fn new(plan: Plan) -> Self {
        Self {
            plan,
            selected: 0,
            shown: None,
            diff: Default::default(),
            comparison: None,
            error: None,
        }
    }
    fn show(&mut self, ui: &mut egui::Ui, remote: &Path, settings: &AppSettings) -> bool {
        let size = ui.ctx().content_rect().size();
        let width = (size.x - 56.).clamp(260., 1000.);
        let height = (size.y - 240.).clamp(100., 520.);
        ui.set_width(width);
        ui.heading(format!("Sync with {}", self.plan.tree.name));
        ui.label(self.plan.root.display().to_string());
        let files = &mut self.plan.files;
        let unresolved = files.iter().filter(|f| f.choice == Choice::Decide).count();
        if files.is_empty() {
            ui.label("The folders already match.");
            return true;
        }
        ui.label(format!("{} changes · {unresolved} unresolved", files.len()));
        ui.separator();
        ui.horizontal_top(|ui| {
            ui.allocate_ui(Vec2::new(width * 0.33, height), |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("changes")
                    .max_height(height)
                    .show(ui, |ui| {
                        for (i, row) in files.iter().enumerate() {
                            let symbol = match row.choice {
                                Choice::Upload => "↑",
                                Choice::Download => "↓",
                                Choice::Decide => "!",
                                Choice::Local => "↑",
                                Choice::Remote => "↓",
                                Choice::Both => "⇅",
                            };
                            if ui
                                .selectable_label(
                                    i == self.selected,
                                    format!("{symbol}  {}", row.path),
                                )
                                .clicked()
                            {
                                self.selected = i;
                            }
                        }
                    });
            });
            let row = &mut files[self.selected];
            ui.allocate_ui(Vec2::new(width * 0.64, height), |ui| {
                ui.strong(&row.path);
                match row.choice {
                    Choice::Upload => {
                        ui.label("Local only · Upload to Overleaf");
                    }
                    Choice::Download => {
                        ui.label("Overleaf only · Download to this folder");
                    }
                    _ => {
                        ui.horizontal_wrapped(|ui| {
                            if row.text {
                                let keep = ui.selectable_value(
                                    &mut row.choice,
                                    Choice::Local,
                                    "Use local",
                                );
                                observe("overleaf.link.local", &keep);
                            }
                            let remote = ui.selectable_value(
                                &mut row.choice,
                                Choice::Remote,
                                "Use Overleaf",
                            );
                            observe("overleaf.link.remote", &remote);
                            if !row.text {
                                ui.selectable_value(&mut row.choice, Choice::Both, "Keep both");
                            }
                        });
                        if row.choice == Choice::Remote {
                            ui.small("The old local copy will be saved in .tiptoptyp.");
                        }
                        if row.choice == Choice::Both {
                            ui.small("The local copy gets a -local suffix and syncs separately.");
                        }
                    }
                }
                if !row.text {
                    ui.label(if row.folder { "Folder" } else { "Binary file" });
                    return;
                }
                if self.shown != Some(self.selected) {
                    self.shown = Some(self.selected);
                    self.comparison = None;
                    let local = self.plan.root.clone();
                    let remote = remote.to_owned();
                    let row = row.clone();
                    self.error = self
                        .diff
                        .start_and_repaint("Compare Overleaf file", ui.ctx(), move || {
                            let (before, after) = row.sources(&local, &remote)?;
                            Ok(DocumentDiff::new(before, &after))
                        })
                        .err();
                }
                match self.diff.poll() {
                    LatestJobPoll::Ready(diff) => self.comparison = Some(diff),
                    LatestJobPoll::Failed(e) => self.error = Some(e),
                    _ => {}
                }
                if let Some(error) = &self.error {
                    ui.colored_label(error_color(ui.ctx()), error);
                } else if let Some(diff) = &self.comparison {
                    ui.label("− Overleaf     + Local");
                    ui.allocate_ui(
                        Vec2::new(ui.available_width(), (height - 100.).max(50.)),
                        |ui| {
                            full_view::show_styled_comparison(
                                ui,
                                diff,
                                ui.id().with(("link-diff", self.selected)),
                                Path::new(&row.path),
                                settings,
                            );
                        },
                    );
                } else {
                    ui.spinner();
                }
            });
        });
        unresolved == 0 && self.error.is_none()
    }
}
impl State {
    pub(in crate::app) fn sync_modal_open(&self) -> bool {
        !matches!(self.link, Flow::Idle | Flow::Download(_))
    }
}
impl EditorApp {
    pub(in crate::app) fn link_unavailable(&self, forget: bool) -> Option<&'static str> {
        let s = &self.overleaf;
        if s.link.active() || s.storage_job.is_running() {
            return Some("Finish the current sync review first.");
        }
        if forget {
            if !self.overleaf_persistent_path(&self.workspace_root) {
                return Some("Open a linked local folder first.");
            }
            if s.offline_transition_busy()
                || s.files.delivering(s.epoch)
                || self.overleaf_file_operation_pending()
                || !s.offline.saved()
            {
                return Some("Wait for the current file operation to finish.");
            }
        } else if self.is_overleaf_path(&self.workspace_root)
            || self.workspace_root.parent().is_none()
            || self.workspace.is_none()
        {
            return Some("Open a local workspace first.");
        }
        None
    }
    pub(in crate::app) fn choose_workspace_sync(&mut self, forget: bool, ctx: &egui::Context) {
        if let Some(error) = self.link_unavailable(forget) {
            self.report_action(NoticeKind::Error, error);
            return;
        }
        if forget {
            self.hide_overleaf(ctx);
            self.overleaf.link = Flow::ConfirmForget;
        } else {
            let root = self.workspace_root.clone();
            self.stage_overleaf_workspace(&root, ctx);
        }
    }
    fn clear_overleaf_link(&mut self, ctx: &egui::Context) {
        self.hide_overleaf(ctx);
        let epoch = self.overleaf.epoch.saturating_add(1);
        self.overleaf = State {
            context: Some(ctx.clone()),
            epoch,
            ..Default::default()
        };
        ctx.request_repaint();
    }
    fn finish_link(&mut self, done: Done, ctx: &egui::Context) -> Result<(), String> {
        self.clear_overleaf_link(ctx);
        if done.forget {
            let mut settings = self
                .pending_settings
                .clone()
                .unwrap_or_else(|| self.settings.clone());
            if settings
                .overleaf_storage_preference(done.project.url())?
                .directory
                .as_deref()
                .map(Path::new)
                == Some(&done.root)
            {
                settings.set_overleaf_storage_preference(done.project.url(), Default::default())?;
            }
            if is_mirror_path(&done.root) {
                settings.detached_overleaf_copies.insert(done.root.clone());
            }
            settings.remember_workspace(&done.root);
            self.queue_settings(settings, ctx);
            self.refresh_workspace();
            self.report_action(NoticeKind::Info, "Overleaf sync removed · local files kept");
        } else {
            self.open_stored_overleaf_project(&done.project, &done.root, None, ctx)?;
            self.report_action(NoticeKind::Info, "Workspace linked · syncing with Overleaf");
        }
        Ok(())
    }
    pub(in crate::app) fn show_workspace_sync(&mut self, ctx: &egui::Context) {
        let mut flow = std::mem::take(&mut self.overleaf.link);
        let mut accept = false;
        let mut cancel = false;
        let mut finished = None;
        let result = (|| -> Result<(), String> {
            match &mut flow {
                Flow::Idle => return Ok(()),
                Flow::Download(root) => {
                    let Some(c) = self.overleaf.connection.as_ref() else {
                        return Ok(());
                    };
                    if !self.overleaf.visible {
                        cancel = true;
                        return Ok(());
                    }
                    if !c.online()
                        || c.hydration.pending()
                        || self.overleaf.offline_transition_busy()
                    {
                        return Ok(());
                    }
                    let remote = c.storage.clone().ok_or("The Overleaf preview closed.")?;
                    let tree = c
                        .model
                        .tree()
                        .ok_or("Overleaf did not send a file list.")?
                        .clone();
                    let root = root.clone();
                    self.hide_overleaf(ctx);
                    let mut job = LatestJob::default();
                    job.start_and_repaint("Compare workspace with Overleaf", ctx, move || {
                        link::compare(&root, remote.root(), &tree)
                    })?;
                    flow = Flow::Compare(job);
                    ctx.request_repaint();
                }
                Flow::Compare(job) => match job.poll() {
                    LatestJobPoll::Ready(plan) => {
                        flow = Flow::Review(Box::new(Review::new(plan)));
                        ctx.request_repaint();
                    }
                    LatestJobPoll::Failed(error) => return Err(error),
                    _ => {}
                },
                Flow::Committing(job) => match job.poll() {
                    LatestJobPoll::Ready(done) => {
                        finished = Some(done);
                        return Ok(());
                    }
                    LatestJobPoll::Failed(error) => return Err(error),
                    _ => {}
                },
                _ => {}
            }
            let Some(connection) = self.overleaf.connection.as_ref() else {
                cancel = true;
                return Ok(());
            };
            let forget = matches!(flow, Flow::ConfirmForget);
            let busy = matches!(flow, Flow::Committing(_));
            let response =
                egui::Modal::new(egui::Id::new("overleaf-sync-review")).show(ctx, |ui| {
                    let enabled = match &mut flow {
                        Flow::Review(review) => {
                            let resolved = review.show(ui, &connection.root, &self.settings);
                            let clean = !self.document_workflow.save_in_flight()
                                && !self.tabs.ids().any(|id| {
                                    self.document_for_tab(id).is_some_and(|d| {
                                        d.is_dirty()
                                            && d.path()
                                                .as_ref()
                                                .is_some_and(|p| p.starts_with(&review.plan.root))
                                    })
                                });
                            if !clean {
                                ui.label("Save local edits before syncing.");
                            }
                            resolved
                                && clean
                                && connection.online()
                                && !connection.hydration.pending()
                        }
                        Flow::ConfirmForget => {
                            ui.heading("Forget Overleaf sync?");
                            ui.label("Keep all local files. Queued edits will stay local.");
                            !self.overleaf.offline_transition_busy()
                                && !self.overleaf.files.delivering(self.overleaf.epoch)
                                && self.overleaf.offline.saved()
                        }
                        Flow::Failed(error) => {
                            ui.colored_label(error_color(ctx), error);
                            false
                        }
                        _ => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(if busy {
                                    "Updating workspace…"
                                } else {
                                    "Comparing folders…"
                                });
                            });
                            false
                        }
                    };
                    if !busy {
                        ui.separator();
                        ui.horizontal(|ui| {
                            if matches!(flow, Flow::ConfirmForget | Flow::Review(_)) {
                                let submit = ui.add_enabled(
                                    enabled,
                                    egui::Button::new(if forget {
                                        "Forget sync"
                                    } else {
                                        "Sync workspace"
                                    }),
                                );
                                observe("overleaf.link.accept", &submit);
                                accept = submit.clicked()
                                    || enabled
                                        && ctx.input(|i| i.key_pressed(egui::Key::Enter))
                                        && ctx.memory(|m| m.focused().is_none());
                            }
                            let button = ui.button("Cancel");
                            observe("overleaf.link.cancel", &button);
                            cancel = button.clicked();
                        });
                    }
                });
            if !busy && (cancel || response.should_close()) {
                if forget {
                    flow = Flow::Idle;
                } else {
                    cancel = true;
                }
                return Ok(());
            }
            if accept {
                let project = connection.project.clone();
                let profile = self
                    .overleaf
                    .mirror_profile()
                    .ok_or("Missing Overleaf login profile.")?;
                let storage: Arc<StorageLease> =
                    connection.storage.clone().ok_or("The workspace closed.")?;
                let mut job = ExclusiveJob::default();
                let plan = if let Flow::Review(review) = std::mem::take(&mut flow) {
                    if connection.model.tree() != Some(&review.plan.tree) {
                        return Err("The project changed. Compare the folders again.".into());
                    }
                    Some(review.plan)
                } else {
                    None
                };
                // Freeze the staging copy while verifying the review on disk.
                self.overleaf.browser = BrowserLifecycle::Closed;
                self.overleaf.events = None;
                self.overleaf.sender = None;
                self.overleaf.connection.as_mut().unwrap().transport = Transport::Offline;
                job.start_and_repaint("Update Overleaf link", ctx, move || {
                    let root = if let Some(plan) = plan {
                        link::apply(&plan, storage.root(), &project, profile)?;
                        plan.root
                    } else {
                        link::forget(storage.root(), &project)?;
                        storage.root().to_owned()
                    };
                    Ok(Done {
                        root,
                        project,
                        forget,
                    })
                })?;
                flow = Flow::Committing(job);
            }
            Ok(())
        })();
        if let Some(done) = finished {
            if let Err(error) = self.finish_link(done, ctx) {
                self.report_action(NoticeKind::Error, error);
            }
        } else if cancel {
            if self
                .overleaf
                .connection
                .as_ref()
                .is_some_and(|c| !c.persistent())
            {
                self.clear_overleaf_link(ctx);
            }
        } else if let Err(error) = result {
            self.overleaf.link = Flow::Failed(error);
            ctx.request_repaint();
        } else {
            self.overleaf.link = flow;
        }
    }
}
