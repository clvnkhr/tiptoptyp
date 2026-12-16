//! The browser normally rejoins by itself. If it does not, reload the same
//! project on the same browser profile, without raising a window or stealing focus.
use super::*;

#[derive(Default)]
pub(super) enum Retry {
    #[default]
    Idle,
    Waiting {
        epoch: u64,
        due: Instant,
        delay: Duration,
    },
}

impl Retry {
    fn remaining(&mut self, epoch: u64, now: Instant) -> Option<Duration> {
        let delay = match self {
            Self::Waiting {
                epoch: owner,
                due,
                delay,
            } if *owner == epoch => {
                if *due > now {
                    return Some(*due - now);
                }
                (*delay * 2).min(Duration::from_secs(60))
            }
            _ => {
                let delay = Duration::from_secs(5);
                *self = Self::Waiting {
                    epoch,
                    due: now + delay,
                    delay,
                };
                return Some(delay);
            }
        };
        *self = Self::Waiting {
            epoch,
            due: now + delay,
            delay,
        };
        None
    }
}

impl EditorApp {
    pub(super) fn retry_overleaf_connection(&mut self, context: &egui::Context) {
        let state = &mut self.overleaf;
        let Some(connection) = state.connection.as_ref() else {
            return;
        };
        if connection.online()
            || state.offline.active()
            || state.offline.departed
            || state.pending_storage.is_some()
            || state.authentication.required()
            || matches!(state.browser_status, activity::BrowserStatus::SignedOut)
            || state.storage_job.is_running()
            || state.mirror_profile() != state.browser_profile
            || !connection.persistent()
            || connection.model.epoch() != state.epoch
            || state.browser.is_none()
            || state.address_draft
            || state.url_editing
        {
            state.retry = Retry::Idle;
            return;
        }
        if let Some(wait) = state.retry.remaining(state.epoch, Instant::now()) {
            context.request_repaint_after(wait);
            return;
        }
        // Never reset an uncertain file mutation or interrupt a local receipt.
        if !state.save.active() && !state.io.is_running() && !self.overleaf_file_operation_pending()
        {
            let state = &mut self.overleaf;
            if state.events.is_none() {
                // A protocol error retired the old inbox. A new epoch is required.
                if let Err(error) = self.resume_overleaf(context) {
                    self.overleaf.error = Some(error);
                }
            } else if let Some(browser) = state.browser.as_ref() {
                let project = &state.connection.as_ref().unwrap().project;
                if let Err(error) = browser.navigate(project.url()) {
                    state.error = Some(error);
                }
            }
        }
        context.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retry_is_bounded_and_does_not_carry_between_connections() {
        let mut state = Retry::Idle;
        let mut now = Instant::now();
        for seconds in [5, 10, 20, 40, 60, 60] {
            let delay = Duration::from_secs(seconds);
            assert_eq!(state.remaining(1, now), Some(delay));
            now += delay;
            assert_eq!(state.remaining(1, now), None);
        }
        assert_eq!(state.remaining(2, now), Some(Duration::from_secs(5)));
    }
}
