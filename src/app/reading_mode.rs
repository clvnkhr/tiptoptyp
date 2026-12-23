//! A preview can remain interactive long after the editor has gone unused.
use super::*;

const DELAY: Duration = Duration::from_secs(60 * 60);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Owner {
    source: DocumentKey,
    preview: Option<u64>,
    interactive: bool,
}
#[derive(Default)]
pub(super) enum State {
    #[default]
    Editing,
    Waiting {
        owner: Owner,
        deadline: Instant,
    },
    Reading(Owner),
}
#[derive(Debug, PartialEq, Eq)]
enum Transition {
    None,
    Wait(Duration),
    Pause,
    Resume(Owner),
}
impl State {
    pub(super) fn asleep(&self) -> bool {
        matches!(self, Self::Reading(_))
    }
    fn observe(&mut self, now: Instant, next: Option<Owner>) -> Transition {
        if let Self::Reading(old) = *self {
            if Some(old) == next {
                return Transition::None;
            }
            *self = Self::Editing;
            return Transition::Resume(old);
        }
        let Some(owner) = next else {
            *self = Self::Editing;
            return Transition::None;
        };
        if let Self::Waiting {
            owner: old,
            deadline,
        } = *self
            && old == owner
        {
            if now < deadline {
                return Transition::Wait(deadline - now);
            }
            *self = Self::Reading(owner);
            return Transition::Pause;
        }
        *self = Self::Waiting {
            owner,
            deadline: now + DELAY,
        };
        Transition::Wait(DELAY)
    }
}
impl EditorApp {
    pub(super) fn update_reading_mode(&mut self, context: &egui::Context, now: Instant) {
        let next = (self.view_mode == ViewMode::Preview
            && self.settings.preview_reading_mode
            && !self.tabs.is_empty()
            && self.lifecycle.allows_document_work()
            && !self.workspace_switch.active()
            && !self.document_workflow.save_in_flight()
            && !self.local_save.is_running()
            && self.formatting == formatting::State::Idle
            && self.snapshot_scene.is_none())
        .then(|| Owner {
            source: self.document().key(),
            preview: self.tabs.preview_id(),
            interactive: self.interactive_preview_requested(),
        });
        match self.reading.observe(now, next) {
            Transition::None => {}
            Transition::Wait(delay) => context.request_repaint_after(delay),
            Transition::Pause => {
                self.park_tex_language_services();
                self.park_writing_checker();
                self.park_ltex_language_service();
                if !self.overleaf_persistent_path(&self.workspace_root) {
                    self.workspace_service.unsubscribe();
                    self.activity.watcher = crate::activity::Activity::Idle;
                }
                self.activity.workspace = crate::activity::Activity::Idle;
                self.project_index_job.supersede();
                self.terminal.release_hidden_presentation_caches();
                self.release_parked_source_rendering(context);
                // Tinymist owns the live SVG document, including its reverse
                // navigation. A raster PDF does not need an editor server.
                if !self.interactive_preview_requested()
                    && self.tinymist_sync.generation().is_some()
                {
                    self.stop_tinymist_session();
                }
            }
            Transition::Resume(old) => {
                self.reset_parked_source();
                if self.lifecycle.allows_document_work() {
                    self.follow_folder_moves(context);
                    self.request_workspace_scan(self.project_root());
                    self.schedule_project_index();
                    self.git.request_refresh();
                    self.poll_external_file_change(context, true);
                    if !old.interactive
                        && self.tinymist_sync.generation().is_none()
                        && self.document().kind().is_typst()
                    {
                        self.restart_tinymist();
                    }
                }
                context.request_repaint();
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reading_deadline_belongs_to_one_preview_and_wakes_on_seek_or_departure() {
        let context = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let app = EditorApp::dormant_for_tests(&context, dir.path().into());
        let a = Owner {
            source: app.document().key(),
            preview: Some(1),
            interactive: false,
        };
        let b = Owner {
            preview: Some(2),
            ..a
        };
        let now = Instant::now();
        let mut s = State::default();
        assert_eq!(s.observe(now, Some(a)), Transition::Wait(DELAY));
        assert_eq!(
            s.observe(now + DELAY - Duration::from_secs(1), Some(a)),
            Transition::Wait(Duration::from_secs(1))
        );
        assert_eq!(s.observe(now + DELAY, Some(b)), Transition::Wait(DELAY));
        assert_eq!(s.observe(now + DELAY * 2, Some(b)), Transition::Pause);
        assert_eq!(s.observe(now + DELAY * 3, Some(b)), Transition::None);
        assert!(matches!(s.observe(now+DELAY*3,None),Transition::Resume(old) if old==b));
        assert!(!s.asleep());
        assert_eq!(s.observe(now + DELAY * 3, None), Transition::None);
    }
}
