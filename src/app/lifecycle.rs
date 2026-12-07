//! Document services have a lifetime distinct from their retained native host.
use std::time::{Duration, Instant};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum DocumentLifecycle {
    #[default]
    Active,
    Dormant,
    ResumePending,
}

impl DocumentLifecycle {
    pub(super) fn suspend(&mut self) -> bool {
        if *self == Self::Dormant {
            return false;
        }
        *self = Self::Dormant;
        true
    }

    pub(super) fn request_resume(&mut self) {
        if *self == Self::Dormant {
            *self = Self::ResumePending;
        }
    }

    pub(super) fn needs_visible_window(self) -> bool {
        self == Self::ResumePending
    }

    pub(super) fn allows_document_work(self) -> bool {
        self == Self::Active
    }

    /// Called after queued replacements/preferences, only in a visible owner.
    pub(super) fn activate(&mut self) -> bool {
        if *self != Self::ResumePending {
            return false;
        }
        *self = Self::Active;
        true
    }
}

/// Open windows keep their document and presentation independently of the
/// language services that are only needed while editing.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum BackgroundActivity {
    #[default]
    Engaged,
    WaitingSince(Instant),
    Parked,
}

impl BackgroundActivity {
    pub(super) fn is_parked(self) -> bool {
        self == Self::Parked
    }

    pub(super) fn observe(
        &mut self,
        focused: Option<bool>,
        now: Instant,
        timeout: Option<Duration>,
    ) -> Option<Duration> {
        let Some(timeout) = timeout else {
            *self = Self::Engaged;
            return None;
        };
        let since = match (focused, *self) {
            (Some(true), _) => {
                *self = Self::Engaged;
                return None;
            }
            (Some(false), Self::Engaged) => now,
            (Some(false), Self::WaitingSince(since)) => since,
            // An unknown observation cannot park or wake document resources.
            _ => return None,
        };
        let remaining = timeout.saturating_sub(now.saturating_duration_since(since));
        if remaining.is_zero() {
            *self = Self::Parked;
            None
        } else {
            *self = Self::WaitingSince(since);
            Some(remaining)
        }
    }

    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Engaged => "engaged",
            Self::WaitingSince(_) => "waiting",
            Self::Parked => "parked",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_close_reopen_and_settings_changes_cannot_duplicate_service_starts() {
        let mut state = DocumentLifecycle::default();
        assert!(!state.activate());
        for _ in 0..3 {
            assert!(state.suspend());
            assert!(!state.suspend());
            for _ in 0..100 {
                assert!(!state.allows_document_work());
                assert!(
                    !state.activate(),
                    "host/settings frames do not reopen documents"
                );
            }
            state.request_resume();
            state.request_resume();
            assert!(state.needs_visible_window());
            assert!(
                !state.allows_document_work(),
                "queued changes must settle before starting services"
            );
            assert!(state.activate());
            assert!(!state.activate());
            assert!(state.allows_document_work());
        }
    }

    #[test]
    fn losing_focus_parks_at_one_deadline_and_regaining_it_starts_a_new_grace() {
        let mut state = BackgroundActivity::default();
        let now = Instant::now();
        let timeout = Duration::from_millis(500);
        let last = Duration::from_millis(499);
        assert_eq!(state.observe(None, now, Some(timeout)), None);
        assert_eq!(
            state.observe(Some(false), now, Some(timeout)),
            Some(timeout)
        );
        assert_eq!(
            state.observe(Some(false), now + last, Some(timeout)),
            Some(Duration::from_millis(1))
        );
        assert!(!state.is_parked());
        assert_eq!(state.observe(Some(true), now + last, Some(timeout)), None);

        let again = now + timeout;
        assert_eq!(
            state.observe(Some(false), again, Some(timeout)),
            Some(timeout)
        );
        assert_eq!(state.observe(None, again + timeout, Some(timeout)), None);
        assert!(!state.is_parked());
        assert_eq!(
            state.observe(Some(false), again + timeout, Some(timeout)),
            None
        );
        assert!(state.is_parked());
        assert_eq!(state.observe(None, again + timeout, Some(timeout)), None);
        assert!(state.is_parked());
        assert_eq!(
            state.observe(Some(true), again + timeout, Some(timeout)),
            None
        );
        assert!(!state.is_parked());
    }

    #[test]
    fn delay_changes_use_elapsed_time_and_turning_off_parking_wakes_the_window() {
        let mut state = BackgroundActivity::default();
        let now = Instant::now();
        let slow = Duration::from_secs(60);
        let quick = Duration::from_millis(500);
        assert_eq!(state.observe(Some(false), now, Some(slow)), Some(slow));
        assert_eq!(state.observe(Some(false), now + quick, Some(quick)), None);
        assert!(state.is_parked());
        assert_eq!(state.observe(None, now + quick, None), None);
        assert_eq!(state, BackgroundActivity::Engaged);
        assert_eq!(state.observe(Some(false), now + slow, None), None);
        assert_eq!(state, BackgroundActivity::Engaged);
        assert_eq!(
            state.observe(Some(false), now + slow, Some(quick)),
            Some(quick)
        );
    }

    #[test]
    fn close_before_pending_resume_cancels_the_start() {
        let mut state = DocumentLifecycle::Dormant;
        state.request_resume();
        assert!(state.suspend());
        assert!(!state.activate());
        assert!(!state.needs_visible_window());
    }
}
