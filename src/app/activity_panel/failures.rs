//! Stable activity failures enter the shared status history once per incident.
use crate::activity::Activity;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct ObservedFailures {
    previous: HashMap<&'static str, String>,
}

impl ObservedFailures {
    pub(super) fn observe(
        &mut self,
        name: &'static str,
        state: Activity,
    ) -> Option<(&'static str, String)> {
        match state {
            Activity::Failed(error) => {
                let source = failure_source(name);
                let seen = self.previous.iter().any(|(&other, previous)| {
                    failure_source(other) == source && previous == &error
                });
                if !seen {
                    self.previous.insert(name, error.clone());
                    Some((source, error))
                } else if self.previous.get(name) == Some(&error) {
                    None
                } else {
                    self.previous.insert(name, error);
                    None
                }
            }
            Activity::Idle | Activity::Inactive(_) => {
                self.previous.remove(name);
                None
            }
            // A retry may be in flight while the original failure is unresolved.
            Activity::Pending(_) | Activity::Running => None,
        }
    }
}

fn failure_source(name: &'static str) -> &'static str {
    match name {
        "Overleaf sync" | "Overleaf save" => "Overleaf",
        "Typst diagnostics" => "Tinymist",
        "Unicode" => "Harper",
        "File watcher" => "Workspace",
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_and_activity_aliases_share_one_report_until_recovery() {
        let mut failures = ObservedFailures::default();
        let error = || Activity::Failed("Connection lost".into());
        assert_eq!(
            failures.observe("Overleaf", error()),
            Some(("Overleaf", "Connection lost".into()))
        );
        assert!(failures.observe("Overleaf save", error()).is_none());
        assert!(failures.observe("Overleaf", Activity::Running).is_none());
        assert!(failures.observe("Overleaf", error()).is_none());

        assert!(failures.observe("Overleaf", Activity::Idle).is_none());
        assert!(failures.observe("Overleaf save", Activity::Idle).is_none());
        assert!(failures.observe("Overleaf", error()).is_some());
        assert!(
            failures
                .observe("Overleaf", Activity::Failed("Permission denied".into()))
                .is_some()
        );
    }
}
