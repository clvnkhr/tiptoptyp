//! Document services have a lifetime distinct from their retained native host.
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

const BACKGROUND_GRACE: std::time::Duration = std::time::Duration::from_secs(60);

/// Open windows keep their document and presentation independently of the
/// language services that are only needed while editing.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum BackgroundActivity {
    #[default]
    Engaged,
    WaitingUntil(std::time::Instant),
    Parked,
}

impl BackgroundActivity {
    pub(super) fn is_parked(self) -> bool {
        self == Self::Parked
    }

    pub(super) fn observe(
        &mut self,
        focused: Option<bool>,
        now: std::time::Instant,
    ) -> Option<std::time::Duration> {
        match (focused, *self) {
            (Some(true), _) => *self = Self::Engaged,
            (Some(false), Self::Engaged) => *self = Self::WaitingUntil(now + BACKGROUND_GRACE),
            (Some(false), Self::WaitingUntil(deadline)) if now >= deadline => *self = Self::Parked,
            // A window host may have no focus information while restoring.
            // An unknown observation must neither park nor wake its resources.
            _ => {}
        }
        match *self {
            Self::WaitingUntil(deadline) if focused == Some(false) => {
                Some(deadline.saturating_duration_since(now))
            }
            _ => None,
        }
    }

    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Engaged => "engaged",
            Self::WaitingUntil(_) => "waiting",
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
        use std::time::{Duration, Instant};

        let mut state = BackgroundActivity::default();
        let now = Instant::now();
        assert_eq!(state.observe(None, now), None);
        assert_eq!(state.observe(Some(false), now), Some(BACKGROUND_GRACE));
        assert_eq!(
            state.observe(Some(false), now + Duration::from_secs(59)),
            Some(Duration::from_secs(1))
        );
        assert!(!state.is_parked());
        assert_eq!(
            state.observe(Some(true), now + Duration::from_secs(59)),
            None
        );

        let again = now + Duration::from_secs(61);
        assert_eq!(state.observe(Some(false), again), Some(BACKGROUND_GRACE));
        assert_eq!(state.observe(None, again + BACKGROUND_GRACE), None);
        assert!(!state.is_parked());
        assert_eq!(state.observe(Some(false), again + BACKGROUND_GRACE), None);
        assert!(state.is_parked());
        assert_eq!(state.observe(None, again + BACKGROUND_GRACE), None);
        assert!(state.is_parked());
        assert_eq!(state.observe(Some(true), again + BACKGROUND_GRACE), None);
        assert!(!state.is_parked());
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
