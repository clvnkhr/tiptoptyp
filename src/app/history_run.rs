//! Repeated history navigation must paint the current buffer at every step.
//! Expensive background consumers can skip intermediate revisions.
use super::*;

pub(super) const QUIET: Duration = Duration::from_millis(125);
#[derive(Default)]
pub(super) enum State {
    #[default]
    Idle,
    Single(DocumentKey, Instant),
    Repeating(DocumentKey, Instant),
}
impl State {
    pub(super) fn moved(&mut self, previous: DocumentKey, next: DocumentKey, now: Instant) {
        *self = match *self {
            Self::Single(key, until) | Self::Repeating(key, until)
                if key == previous && now < until =>
            {
                Self::Repeating(next, now + QUIET)
            }
            _ => Self::Single(next, now + QUIET),
        }
    }
    pub(super) fn deferring(&self, current: DocumentKey) -> bool {
        matches!(self,Self::Repeating(key,_) if current==*key)
    }
    fn poll(&mut self, current: DocumentKey, now: Instant, interrupt: bool) -> Option<Duration> {
        match *self {
            Self::Repeating(key, until) if current == key && !interrupt && now < until => {
                Some(until - now)
            }
            Self::Single(key, until) if current == key && !interrupt && now < until => None,
            _ => {
                *self = Self::Idle;
                None
            }
        }
    }
}
impl EditorApp {
    pub(super) fn advance_history(&mut self, context: &egui::Context) {
        let current = self.document().key();
        let was_repeating = self.history_run.deferring(current);
        let interrupt = was_repeating
            && context.input(|i| {
                !i.focused
                    || i.events.iter().any(|event| {
                        matches!(
                            event,
                            egui::Event::PointerButton { pressed: true, .. }
                                | egui::Event::Paste(_)
                                | egui::Event::Cut
                                | egui::Event::Text(_)
                                | egui::Event::Key {
                                    pressed: true,
                                    repeat: false,
                                    ..
                                }
                        )
                    })
            });
        if let Some(remaining) = self.history_run.poll(current, Instant::now(), interrupt) {
            context.request_repaint_after(remaining);
        } else if was_repeating && let Err(error) = self.sync_tinymist_change() {
            self.preview.tinymist_state = ServiceState::Degraded(error);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_consecutive_moves_defer_background_work_and_only_until_quiet() {
        let context = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let app = EditorApp::dormant_for_tests(&context, dir.path().into());
        let a = app.document().key();
        let b = a.after_edit();
        let c = b.after_edit();
        let d = c.after_edit();
        let mut history = State::default();
        let now = Instant::now();
        history.moved(a, b, now);
        assert!(!history.deferring(b));
        history.moved(b, c, now);
        assert!(history.deferring(c));
        assert!(!history.deferring(b));
        assert_eq!(history.poll(c, now, false), Some(QUIET));
        history.moved(c, d, now + QUIET / 2);
        assert_eq!(history.poll(d, now + QUIET, false), Some(QUIET / 2));
        assert_eq!(history.poll(d, now + QUIET * 2, false), None);
        assert!(!history.deferring(d));
        history.moved(a, b, now);
        history.moved(b, c, now);
        assert!(history.poll(c, now, true).is_none());
        assert!(!history.deferring(c));
    }
}
