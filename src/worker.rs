mod exclusive;
#[cfg(test)]
pub(crate) use exclusive::take_matching_detached_completion;
pub(crate) use exclusive::{
    ExclusiveJob, OperationSummary, has_active_operations, take_detached_completions,
};
mod latest_queue;
pub(crate) use latest_queue::{LatestReceiver, LatestSender, latest_channel};
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

use eframe::egui;

/// Drains valid events first, then reports service termination exactly once.
/// An empty queue and a dead worker must not both look like "still loading".
pub(crate) fn poll_service<T>(
    receiver: &Receiver<T>,
    disconnected: &std::sync::atomic::AtomicBool,
) -> Option<Result<T, ()>> {
    use std::sync::atomic::Ordering;
    match receiver.try_recv() {
        Ok(event) => Some(Ok(event)),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => {
            (!disconnected.swap(true, Ordering::AcqRel)).then_some(Err(()))
        }
    }
}

/// A worker can wake its owner, but cannot inspect or mutate the active UI.
#[derive(Clone)]
pub(crate) struct RepaintTarget {
    context: egui::Context,
    viewport: egui::ViewportId,
}
impl RepaintTarget {
    pub(crate) fn new(context: &egui::Context, viewport: egui::ViewportId) -> Self {
        Self {
            context: context.clone(),
            viewport,
        }
    }
    pub(crate) fn current(context: &egui::Context) -> Self {
        Self::new(context, context.viewport_id())
    }
    pub(crate) fn request_repaint(&self) {
        self.request_repaint_of(self.viewport);
    }
    pub(crate) fn request_repaint_of(&self, viewport: egui::ViewportId) {
        self.context.request_repaint_of(viewport);
    }
    pub(crate) fn viewport(&self) -> egui::ViewportId {
        self.viewport
    }
    #[cfg(test)]
    pub(crate) fn test() -> Self {
        Self::current(&egui::Context::default())
    }
}

/// Result of polling the most recently requested one-shot job.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LatestJobPoll<T> {
    Idle,
    Pending,
    Ready(T),
    Failed(String),
}

/// Owns the lifecycle of replaceable, one-shot background work.
///
/// Starting a new job drops the previous receiver, so an older result can no
/// longer replace newer state. A disconnected worker is reported as a failure
/// rather than being mistaken for an indefinitely pending job.
pub(crate) struct LatestJob<T> {
    state: LatestJobState<T>,
}

/// A result receiver belongs only to a running request. A terminal failure is
/// retained for Activity without pretending that there is still work to poll.
enum LatestJobState<T> {
    Idle,
    Running(Receiver<Result<T, String>>),
    Failed(String),
}

impl<T> Default for LatestJob<T> {
    fn default() -> Self {
        Self {
            state: LatestJobState::Idle,
        }
    }
}

impl<T: Send + 'static> LatestJob<T> {
    #[cfg(test)]
    pub(crate) fn start(
        &mut self,
        name: impl Into<String>,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<(), String> {
        self.start_with_repaint(name, None, work)
    }

    /// Synchronize with actual completion without consuming the production
    /// polling path. The timeout only guards a broken/hung test worker; it is
    /// not an assertion about how quickly cold dependencies initialize.
    #[cfg(test)]
    pub(crate) fn wait_until_ready_for_test(&mut self) -> Result<(), String> {
        let LatestJobState::Running(receiver) = &self.state else {
            return Err("No test worker is running".into());
        };
        let result = receiver
            .recv_timeout(std::time::Duration::from_secs(30))
            .map_err(|error| format!("Test worker did not complete: {error}"))?;
        let (sender, receiver) = mpsc::channel();
        sender.send(result).map_err(|error| error.to_string())?;
        self.state = LatestJobState::Running(receiver);
        Ok(())
    }

    pub(crate) fn start_and_repaint(
        &mut self,
        name: impl Into<String>,
        context: &egui::Context,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<(), String> {
        self.start_with_repaint(name, Some(RepaintTarget::current(context)), work)
    }

    fn start_with_repaint(
        &mut self,
        name: impl Into<String>,
        repaint: Option<RepaintTarget>,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<(), String> {
        // Context clones share the active viewport. Remember the originating
        // window before leaving the UI thread instead of consulting it later.
        // Replacing the receiver first makes a failed spawn terminal too: the
        // caller never remains stuck polling an obsolete request.
        self.state = LatestJobState::Idle;
        let (sender, receiver) = mpsc::channel();
        let spawned = thread::Builder::new().name(name.into()).spawn(move || {
            let _span = crate::performance::span("worker.job");
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
                .unwrap_or_else(|_| Err("background worker panicked".into()));
            if sender.send(result).is_ok()
                && let Some(target) = repaint
            {
                target.request_repaint();
            }
        });
        self.accept_spawn(receiver, spawned)
    }

    fn accept_spawn(
        &mut self,
        receiver: Receiver<Result<T, String>>,
        spawned: std::io::Result<thread::JoinHandle<()>>,
    ) -> Result<(), String> {
        match spawned {
            Ok(_worker) => {
                self.state = LatestJobState::Running(receiver);
                Ok(())
            }
            Err(error) => {
                let message = format!("could not start background job: {error}");
                self.state = LatestJobState::Failed(message.clone());
                Err(message)
            }
        }
    }

    pub(crate) fn poll(&mut self) -> LatestJobPoll<T> {
        let LatestJobState::Running(receiver) = &self.state else {
            return LatestJobPoll::Idle;
        };
        match receiver.try_recv() {
            Ok(Ok(value)) => {
                self.state = LatestJobState::Idle;
                LatestJobPoll::Ready(value)
            }
            Ok(Err(error)) => {
                self.state = LatestJobState::Failed(error.clone());
                LatestJobPoll::Failed(error)
            }
            Err(TryRecvError::Empty) => LatestJobPoll::Pending,
            Err(TryRecvError::Disconnected) => {
                let error = "background worker stopped unexpectedly".to_owned();
                self.state = LatestJobState::Failed(error.clone());
                LatestJobPoll::Failed(error)
            }
        }
    }

    pub(crate) fn activity(&self) -> crate::activity::Activity {
        match &self.state {
            LatestJobState::Idle => crate::activity::Activity::Idle,
            LatestJobState::Running(_) => crate::activity::Activity::Running,
            LatestJobState::Failed(error) => crate::activity::Activity::Failed(error.clone()),
        }
    }

    pub(crate) fn is_running(&self) -> bool {
        matches!(self.state, LatestJobState::Running(_))
    }

    /// Supersede acceptance; this does not promise to interrupt running code.
    pub(crate) fn supersede(&mut self) {
        self.state = LatestJobState::Idle;
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn service_disconnection_is_terminal_after_queued_events_are_drained() {
        let (sender, receiver) = mpsc::channel();
        let reported = std::sync::atomic::AtomicBool::new(false);
        assert_eq!(poll_service(&receiver, &reported), None);
        sender.send("finished").unwrap();
        drop(sender);
        assert_eq!(poll_service(&receiver, &reported), Some(Ok("finished")));
        assert_eq!(poll_service(&receiver, &reported), Some(Err(())));
        assert_eq!(poll_service(&receiver, &reported), None);
    }

    fn poll_until_settled<T: Send + 'static>(job: &mut LatestJob<T>) -> LatestJobPoll<T> {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match job.poll() {
                LatestJobPoll::Pending if Instant::now() < deadline => thread::yield_now(),
                result => return result,
            }
        }
    }

    #[test]
    fn successful_job_becomes_ready_and_then_idle() {
        let mut job = LatestJob::default();
        job.start("latest-job-success", || Ok(42)).unwrap();
        job.wait_until_ready_for_test().unwrap();
        assert!(
            job.is_running(),
            "the test barrier leaves acceptance to poll"
        );
        assert_eq!(job.poll(), LatestJobPoll::Ready(42));
        assert_eq!(job.poll(), LatestJobPoll::Idle);
    }

    #[test]
    fn completion_repaints_its_origin_after_another_window_becomes_current() {
        let context = egui::Context::default();
        let origin = egui::ViewportId::from_hash_of("git-in-second-document");
        let other = egui::ViewportId::from_hash_of("another-document");
        let mut job = LatestJob::default();
        let (release, receiver) = mpsc::channel();
        let mut receiver = Some(receiver);
        // Settle each viewport before observing completion-specific repaints.
        for viewport in [origin, origin, origin, other, other, other, origin] {
            let mut input = egui::RawInput {
                viewport_id: viewport,
                ..Default::default()
            };
            input.viewports.entry(viewport).or_default();
            let mut output = context.run_ui(input, |ui| {
                if viewport == origin
                    && let Some(receiver) = receiver.take()
                {
                    job.start_and_repaint("origin-repaint", ui.ctx(), move || {
                        receiver.recv().unwrap();
                        Ok(42)
                    })
                    .unwrap();
                }
            });
            output.textures_delta.clear();
        }
        let mut input = egui::RawInput {
            viewport_id: other,
            ..Default::default()
        };
        input.viewports.entry(other).or_default();
        let mut output = context.run_ui(input, |_| {});
        output.textures_delta.clear();
        let (repaint_sender, repaint_receiver) = mpsc::channel();
        context.set_request_repaint_callback(move |info| {
            let _ = repaint_sender.send(info.viewport_id);
        });
        release.send(()).unwrap();
        assert_eq!(
            repaint_receiver
                .recv_timeout(Duration::from_secs(2))
                .unwrap(),
            origin
        );
        assert_eq!(poll_until_settled(&mut job), LatestJobPoll::Ready(42));
    }

    #[test]
    fn worker_error_clears_pending_state() {
        let mut job = LatestJob::<()>::default();
        job.start("latest-job-failure", || Err("scan failed".to_owned()))
            .unwrap();
        job.wait_until_ready_for_test().unwrap();
        assert_eq!(job.poll(), LatestJobPoll::Failed("scan failed".to_owned()));
        assert!(!job.is_running());
    }

    #[test]
    fn activity_retains_failure_and_recovers_on_a_new_successful_job() {
        use crate::activity::Activity;
        let mut job = LatestJob::<()>::default();
        job.start("activity-failure", || Err("failed".into()))
            .unwrap();
        assert_eq!(job.activity(), Activity::Running);
        assert!(matches!(
            poll_until_settled(&mut job),
            LatestJobPoll::Failed(_)
        ));
        assert_eq!(job.activity(), Activity::Failed("failed".into()));
        assert_eq!(job.poll(), LatestJobPoll::Idle);
        assert_eq!(job.activity(), Activity::Failed("failed".into()));
        job.start("activity-recovery", || Ok(())).unwrap();
        assert_eq!(job.activity(), Activity::Running);
        assert_eq!(poll_until_settled(&mut job), LatestJobPoll::Ready(()));
        assert_eq!(job.activity(), Activity::Idle);
    }

    #[test]
    fn activity_reports_panics_as_failures() {
        let mut job = LatestJob::<()>::default();
        job.start("activity-panic", || panic!("injected")).unwrap();
        assert_eq!(
            poll_until_settled(&mut job),
            LatestJobPoll::Failed("background worker panicked".into())
        );
        assert!(matches!(
            job.activity(),
            crate::activity::Activity::Failed(_)
        ));
    }

    #[test]
    fn disconnected_worker_is_failed_and_clears_pending_state() {
        let (sender, receiver) = mpsc::channel();
        drop(sender);
        let mut job = LatestJob::<()> {
            state: LatestJobState::Running(receiver),
        };
        assert_eq!(
            job.poll(),
            LatestJobPoll::Failed("background worker stopped unexpectedly".into())
        );
        assert!(matches!(
            job.activity(),
            crate::activity::Activity::Failed(_)
        ));
        assert_eq!(job.poll(), LatestJobPoll::Idle);
    }

    #[test]
    fn injected_spawn_failure_does_not_leave_an_old_job_pending() {
        let (_old_sender, old_receiver) = mpsc::channel();
        let mut job = LatestJob::<()> {
            state: LatestJobState::Running(old_receiver),
        };
        let (_sender, receiver) = mpsc::channel();
        let error = job
            .accept_spawn(
                receiver,
                Err(std::io::Error::other("injected spawn failure")),
            )
            .unwrap_err();
        assert!(error.contains("injected spawn failure"));
        assert_eq!(job.poll(), LatestJobPoll::Idle);
    }

    #[test]
    fn replacing_a_job_rejects_its_stale_result() {
        let mut job = LatestJob::default();
        job.start("latest-job-stale", || Ok(1)).unwrap();
        job.start("latest-job-current", || Ok(2)).unwrap();
        assert_eq!(poll_until_settled(&mut job), LatestJobPoll::Ready(2));
    }

    #[test]
    fn superseding_retires_both_pending_acceptance_and_retained_failure() {
        let mut job = LatestJob::<()>::default();
        let (release, blocked) = mpsc::channel();
        job.start("superseded-pending", move || {
            blocked.recv().unwrap();
            Ok(())
        })
        .unwrap();
        job.supersede();
        assert!(!job.is_running());
        assert_eq!(job.poll(), LatestJobPoll::Idle);
        release.send(()).unwrap();
        job.start("superseded-failure", || Err("obsolete".into()))
            .unwrap();
        assert_eq!(
            poll_until_settled(&mut job),
            LatestJobPoll::Failed("obsolete".into())
        );
        job.supersede();
        assert_eq!(job.activity(), crate::activity::Activity::Idle);
        assert_eq!(job.poll(), LatestJobPoll::Idle);
    }
}
