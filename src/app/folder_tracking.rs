//! A move rebinds existing tabs as a unit. Never reload a buffer to change its path.
use super::*;
use crate::folder_moves::{Locator, rebase};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Tracking {
    folders: BTreeMap<PathBuf, Locator>,
    pub(super) history_changed: bool,
    pub(super) moves: Vec<(PathBuf, PathBuf)>,
}

impl EditorApp {
    pub(super) fn track_folders(&mut self) {
        let mut next = BTreeMap::new();
        let mut old = std::mem::take(&mut self.tracking.folders);
        let roots = std::iter::once(self.workspace_root.as_path()).chain(
            self.tabs.ids().filter_map(|id| {
                self.tabs
                    .pdf_record(Some(id))
                    .document
                    .path()
                    .as_deref()?
                    .parent()
            }),
        );
        for path in roots {
            if !next.contains_key(path)
                && !self.is_overleaf_path(path)
                && let Some(locator) = old.remove(path).or_else(|| Locator::capture(path))
            {
                next.insert(path.to_owned(), locator);
            }
        }
        self.tracking.folders = next;
    }

    pub(super) fn follow_folder_moves(&mut self, context: &egui::Context) -> bool {
        if self.document_workflow.save_in_flight()
            || self.local_save.is_running()
            || self.workspace_switch.active()
            || self.process_close_pending()
        {
            return false;
        }
        let moved = self
            .tracking
            .folders
            .iter()
            .filter_map(|(old, location)| location.moved(old).map(|new| (old.clone(), new)))
            .collect::<Vec<_>>();
        let mut changed = false;
        for (old, new) in moved {
            // A parent's move also covers all its tracked descendants.
            if !self.tracking.folders.contains_key(&old) || self.is_overleaf_path(&new) {
                continue;
            }
            if let Err(error) = self.preflight_parked_rename(&old, &new) {
                self.show_file_error(error);
                continue;
            }
            self.relocate_folder(&old, &new, context);
            changed = true;
        }
        changed
    }
    pub(super) fn relocate_folder(&mut self, old: &Path, new: &Path, context: &egui::Context) {
        rebase(&mut self.workspace_root, old, new);
        for id in self.tabs.ids().collect::<Vec<_>>() {
            let record = self.tabs.record_mut(id).expect("open tab");
            rebase(&mut record.workspace, old, new);
            if let Some(mut path) = record.document.path().clone()
                && path.starts_with(old)
            {
                rebase(&mut path, old, new);
                let kind = record.document.kind();
                record
                    .document
                    .rename(path, kind)
                    .expect("unchanged document kind");
                record.tex_compile_document = None;
                record.pdf_output.invalidate();
            }
        }
        self.settings.relocate_folder(old, new);
        if let Some(settings) = &mut self.pending_settings {
            settings.relocate_folder(old, new);
        }
        self.tracking.moves.push((old.to_owned(), new.to_owned()));
        self.tracking.history_changed = true;
        self.track_folders();
        self.external_file_stamp = None;
        self.external_file_change_notice = None;
        self.workspace = None;
        self.reset_document_services();
        if self.lifecycle.allows_document_work()
            && self
                .preview_document_kind()
                .typesetting_language()
                .is_some()
        {
            self.schedule_compile_now()
        }
        self.invalidate_parked_panes();
        self.report_action(
            NoticeKind::Success,
            format!("Folder moved to {}", new.display()),
        );
        context.request_repaint();
    }
    pub(crate) fn take_folder_moves(&mut self) -> Vec<(PathBuf, PathBuf)> {
        std::mem::take(&mut self.tracking.moves)
    }
}
