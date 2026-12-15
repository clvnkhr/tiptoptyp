//! Native TeX tools. One coordinator per window, started lazily for TeX.
pub(crate) mod autofix;
mod diagnostics;
pub(crate) mod diff;
pub(crate) mod documentation;
mod formatter;
pub(crate) mod whitespace;
pub(crate) use formatter::{format_example, minimal_edits};
pub(crate) mod imports;
pub(crate) mod labels;
pub(crate) mod magic;
pub(crate) mod refactor;
mod session;
pub(crate) mod settings;
mod texlab_labels;
pub(crate) mod tools;

use crate::{
    lsp::{
        Generation,
        protocol::{CompletionItem, LspDiagnostic},
    },
    worker::{LatestSender, RepaintTarget, latest_channel},
};
use settings::{Formatter, TexSettings};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    thread,
    time::Duration,
};
use tiptoptyp_core::{
    document::DocumentKey,
    text::{LspPosition, LspTextEdit},
};
use tools::TexTools;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Provider {
    Texlab,
    Badness,
}
impl Provider {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Texlab => "TexLab",
            Self::Badness => "Badness",
        }
    }
}

#[derive(Clone)]
pub(crate) struct Snapshot {
    pub(crate) generation: Generation,
    pub(crate) key: DocumentKey,
    pub(crate) uri: String,
    pub(crate) source: Arc<str>,
    pub(crate) root: PathBuf,
    pub(crate) settings: TexSettings,
    pub(crate) tools: TexTools,
}
impl Snapshot {
    fn version(&self) -> i32 {
        i32::try_from(self.key.revision).unwrap_or(i32::MAX)
    }
    fn identity(&self) -> Identity {
        Identity {
            generation: self.generation,
            key: self.key,
            uri: self.uri.clone(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Identity {
    pub(crate) generation: Generation,
    pub(crate) key: DocumentKey,
    pub(crate) uri: String,
}
#[derive(Debug, Clone)]
pub(crate) enum RequestKind {
    Format { token: u64 },
    Completion { position: LspPosition, token: u64 },
    Hover { position: LspPosition, token: u64 },
}
#[derive(Debug, Clone)]
pub(crate) struct Request {
    pub(crate) identity: Identity,
    pub(crate) kind: RequestKind,
}
impl Request {
    fn matches(&self, snapshot: &Snapshot) -> bool {
        self.identity == snapshot.identity()
    }
}

pub(crate) enum Event {
    Ready {
        snapshot: Identity,
        provider: Provider,
    },
    Failed {
        snapshot: Identity,
        provider: Provider,
        message: String,
    },
    Diagnostics {
        snapshot: Identity,
        provider: Provider,
        diagnostics: Vec<LspDiagnostic>,
    },
    Formatted {
        request: Request,
        edits: Vec<LspTextEdit>,
    },
    Completed {
        request: Request,
        is_incomplete: bool,
        items: Vec<CompletionItem>,
    },
    Hovered {
        request: Request,
        contents: Option<String>,
    },
    RequestFailed {
        request: Request,
        message: String,
    },
}
impl Event {
    pub(crate) fn identity(&self) -> &Identity {
        match self {
            Self::Ready { snapshot, .. }
            | Self::Failed { snapshot, .. }
            | Self::Diagnostics { snapshot, .. } => snapshot,
            Self::Formatted { request, .. }
            | Self::Completed { request, .. }
            | Self::Hovered { request, .. }
            | Self::RequestFailed { request, .. } => &request.identity,
        }
    }
}

#[derive(Default)]
pub(crate) struct TexService {
    current: Option<Snapshot>,
    generation: u64,
    worker: Option<Worker>,
    providers: [ProviderState; 2],
}
#[derive(Default)]
enum ProviderState {
    #[default]
    NotReady,
    Ready,
    Failed(String),
}
impl ProviderState {
    fn stop(&mut self) {
        if matches!(self, Self::Ready) {
            *self = Self::NotReady;
        }
    }
}
struct Worker {
    snapshots: LatestSender<Option<Snapshot>>,
    requests: SyncSender<Request>,
    events: Arc<Mutex<VecDeque<Event>>>,
    shutdown: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}
// Window closure must not join a busy tool worker on the UI thread. Retain its
// existing thread instead, then join every retired worker during final app exit.
// No reaper thread is created; completed handles are reaped at registration.
#[derive(Default)]
struct WorkerCleanup {
    threads: Mutex<Vec<thread::JoinHandle<()>>>,
}
static WORKER_CLEANUP: WorkerCleanup = WorkerCleanup {
    threads: Mutex::new(Vec::new()),
};
impl WorkerCleanup {
    fn retire(&self, worker: thread::JoinHandle<()>) {
        let mut threads = self
            .threads
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let mut index = 0;
        while index < threads.len() {
            if threads[index].is_finished() {
                let _ = threads.swap_remove(index).join();
            } else {
                index += 1;
            }
        }
        if worker.is_finished() {
            let _ = worker.join();
        } else {
            threads.push(worker);
        }
    }
    fn finish(&self) {
        let threads = std::mem::take(
            &mut *self
                .threads
                .lock()
                .unwrap_or_else(|error| error.into_inner()),
        );
        for worker in threads {
            let _ = worker.join();
        }
    }
}
/// Final-exit barrier, after all open documents have begun shutdown. Also owns
/// cleanup retired by windows that have already closed; ordinary close is free
/// to return while workers terminate and reap their process groups.
pub(crate) fn finish_shutdown() {
    WORKER_CLEANUP.finish();
}

impl TexService {
    fn provider(&self, provider: Provider) -> &ProviderState {
        &self.providers[match provider {
            Provider::Texlab => 0,
            Provider::Badness => 1,
        }]
    }
    fn provider_mut(&mut self, provider: Provider) -> &mut ProviderState {
        &mut self.providers[match provider {
            Provider::Texlab => 0,
            Provider::Badness => 1,
        }]
    }
    pub(crate) fn ready(&self, provider: Provider) -> bool {
        matches!(self.provider(provider), ProviderState::Ready)
    }
    pub(crate) fn error(&self, provider: Provider) -> Option<&str> {
        match self.provider(provider) {
            ProviderState::Failed(error) => Some(error),
            _ => None,
        }
    }

    pub(crate) fn identity(&self) -> Option<&Snapshot> {
        self.current.as_ref()
    }
    pub(crate) fn accepts(&self, identity: &Identity, key: DocumentKey) -> bool {
        key == identity.key
            && self
                .current
                .as_ref()
                .is_some_and(|s| s.identity() == *identity)
    }
    pub(crate) fn synchronize(&mut self, mut snapshot: Snapshot, repaint: RepaintTarget) {
        let restart = self.current.as_ref().is_none_or(|old| {
            old.root != snapshot.root
                || old.settings != snapshot.settings
                || old.tools != snapshot.tools
        });
        if restart {
            self.generation = self.generation.wrapping_add(1).max(1);
            self.providers = Default::default();
        }
        snapshot.generation = Generation(self.generation);
        if self
            .current
            .as_ref()
            .is_some_and(|old| old.identity() == snapshot.identity())
        {
            return;
        }
        let worker = self.worker.get_or_insert_with(|| Worker::new(repaint));
        if worker.snapshots.send(Some(snapshot.clone())).is_ok() {
            self.current = Some(snapshot);
        }
    }
    pub(crate) fn stop(&mut self) {
        if self.current.take().is_some() {
            if let Some(worker) = &self.worker {
                let _ = worker.snapshots.send(None);
            }
            self.providers.iter_mut().for_each(ProviderState::stop);
        }
    }
    pub(crate) fn begin_shutdown(&mut self) {
        self.stop();
        self.worker.take();
    }
    pub(crate) fn request(&self, kind: RequestKind) -> Result<(), String> {
        let snapshot = self.current.as_ref().ok_or("No active TeX document")?;
        let available = match kind {
            RequestKind::Completion { .. } => {
                snapshot.settings.texlab_enabled
                    && snapshot.settings.completion
                    && self.ready(Provider::Texlab)
            }
            RequestKind::Hover { .. } => {
                snapshot.settings.texlab_enabled
                    && snapshot.settings.hover
                    && self.ready(Provider::Texlab)
            }
            RequestKind::Format { .. } => match snapshot.settings.formatter {
                Formatter::Badness => self.ready(Provider::Badness),
                Formatter::TexFmt => snapshot.tools.tex_fmt.is_available(),
                Formatter::Disabled => false,
            },
        };
        if !available {
            return Err("This TeX feature is disabled, unavailable, or still starting; see Settings → TeX tools".into());
        }
        self.worker
            .as_ref()
            .ok_or("TeX worker stopped")?
            .requests
            .try_send(Request {
                identity: snapshot.identity(),
                kind,
            })
            .map_err(|_| "TeX request queue is full or stopped".into())
    }
    pub(crate) fn try_recv(&mut self) -> Option<Event> {
        loop {
            let event = self
                .worker
                .as_ref()?
                .events
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .pop_front()?;
            let identity = event.identity();
            if !self.current.as_ref().is_some_and(|s| {
                s.generation == identity.generation
                    && s.key.owner == identity.key.owner
                    && s.key.epoch == identity.key.epoch
                    && s.uri == identity.uri
            }) {
                continue;
            }
            match &event {
                Event::Ready { provider, .. } => {
                    *self.provider_mut(*provider) = ProviderState::Ready
                }
                Event::Failed {
                    provider, message, ..
                } => *self.provider_mut(*provider) = ProviderState::Failed(message.clone()),
                _ => {}
            }
            return Some(event);
        }
    }
}
impl Worker {
    fn new(repaint: RepaintTarget) -> Self {
        let (snapshots, receiver) = latest_channel::<Option<Snapshot>>();
        let (requests, request_rx) = mpsc::sync_channel::<Request>(16);
        let events = Arc::new(Mutex::new(VecDeque::new()));
        let output = events.clone();
        let shutdown = Arc::new(AtomicBool::new(false));
        let stop = shutdown.clone();
        let worker = thread::Builder::new()
            .name("tiptoptyp-tex".into())
            .spawn(move || {
                let emit = |event: Event| {
                    let mut queue = output.lock().unwrap_or_else(|e| e.into_inner());
                    if queue.len() == 32 {
                        queue.pop_front();
                    }
                    queue.push_back(event);
                    drop(queue);
                    repaint.request_repaint();
                };
                let mut current: Option<Snapshot> = None;
                let mut texlab: Option<session::Session> = None;
                let mut badness: Option<session::Session> = None;
                let mut formatter: Option<formatter::Job> = None;
                while !stop.load(Ordering::Acquire) {
                    let received = if current.is_some() {
                        receiver.recv_timeout(Duration::from_millis(10))
                    } else {
                        receiver
                            .recv()
                            .map_err(|_| mpsc::RecvTimeoutError::Disconnected)
                    };
                    if let Ok(next) = received {
                        if let Some(snapshot) = next {
                            let restart = current
                                .as_ref()
                                .is_none_or(|s| s.generation != snapshot.generation);
                            if restart {
                                texlab = None;
                                badness = None;
                                formatter = None;
                            }
                            if current.as_ref().is_some_and(|s| s.key != snapshot.key) {
                                formatter = None;
                            }
                            for (provider, slot, enabled) in [
                                (
                                    Provider::Texlab,
                                    &mut texlab,
                                    snapshot.settings.texlab_enabled,
                                ),
                                (
                                    Provider::Badness,
                                    &mut badness,
                                    snapshot.settings.needs_badness(),
                                ),
                            ] {
                                if restart && enabled {
                                    match session::Session::start(provider, &snapshot) {
                                        Ok(session) => *slot = Some(session),
                                        Err(message) => emit(Event::Failed {
                                            snapshot: snapshot.identity(),
                                            provider,
                                            message,
                                        }),
                                    }
                                }
                                if let Some(session) = slot {
                                    match session.sync(&snapshot) {
                                        Ok(events) => {
                                            for event in events {
                                                emit(event);
                                            }
                                        }
                                        Err(message) => {
                                            *slot = None;
                                            emit(Event::Failed {
                                                snapshot: snapshot.identity(),
                                                provider,
                                                message,
                                            });
                                        }
                                    }
                                }
                            }
                            current = Some(snapshot);
                        } else {
                            texlab = None;
                            badness = None;
                            formatter = None;
                            current = None;
                        }
                    }
                    let Some(snapshot) = &current else {
                        continue;
                    };
                    for request in request_rx.try_iter() {
                        if !request.matches(snapshot) {
                            continue;
                        }
                        let result = match request.kind {
                            RequestKind::Format { .. }
                                if snapshot.settings.formatter == Formatter::TexFmt =>
                            {
                                formatter = None;
                                formatter::Job::start(snapshot, request.clone())
                                    .map(|job| formatter = Some(job))
                            }
                            RequestKind::Format { .. }
                                if snapshot.settings.formatter == Formatter::Badness =>
                            {
                                badness
                                    .as_mut()
                                    .ok_or("Badness is unavailable".to_owned())
                                    .and_then(|s| s.request(request.clone()))
                            }
                            RequestKind::Format { .. } => Err("TeX formatting is disabled".into()),
                            _ => texlab
                                .as_mut()
                                .ok_or("TexLab is unavailable".to_owned())
                                .and_then(|s| s.request(request.clone())),
                        };
                        if let Err(message) = result {
                            emit(Event::RequestFailed { request, message });
                        }
                    }
                    for (provider, slot) in [
                        (Provider::Texlab, &mut texlab),
                        (Provider::Badness, &mut badness),
                    ] {
                        if let Some(session) = slot {
                            match session.poll() {
                                Ok(events) => {
                                    for event in events {
                                        emit(event);
                                    }
                                }
                                Err(message) => {
                                    *slot = None;
                                    emit(Event::Failed {
                                        snapshot: snapshot.identity(),
                                        provider,
                                        message,
                                    });
                                }
                            }
                        }
                    }
                    if let Some(job) = &mut formatter
                        && let Some(event) = job.poll()
                    {
                        formatter = None;
                        emit(event);
                    }
                }
            })
            .ok();
        Self {
            snapshots,
            requests,
            events,
            shutdown,
            thread: worker,
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        let _ = self.snapshots.send(None);
        if let Some(worker) = self.thread.take() {
            WORKER_CLEANUP.retire(worker);
        }
    }
}

/// Resolve a batch in one forward scan, preserving server order. Diagnostics
/// must not rebuild a whole-document index for every underline on the UI thread.
pub(crate) fn diagnostic_locations(
    source: &str,
    diagnostics: &[LspDiagnostic],
) -> Vec<Option<crate::diagnostics::DiagnosticLocation>> {
    let mut order: Vec<_> = (0..diagnostics.len()).collect();
    order.sort_unstable_by_key(|&i| {
        (
            diagnostics[i].range.start.line.get(),
            diagnostics[i].range.start.character.get(),
        )
    });
    let mut locations = vec![None; diagnostics.len()];
    let mut chars = source.chars().peekable();
    let (mut line, mut utf16, mut column) = (0usize, 0usize, 0usize);
    for index in order {
        let position = diagnostics[index].range.start;
        let (target_line, target_column) = (
            position.line.get() as usize,
            position.character.get() as usize,
        );
        while line < target_line || (line == target_line && utf16 < target_column) {
            let Some(&ch) = chars.peek() else {
                break;
            };
            if line == target_line
                && (ch == '\n' || (ch == '\r' && chars.clone().nth(1) == Some('\n')))
            {
                break;
            }
            chars.next();
            if ch == '\n' {
                line += 1;
                utf16 = 0;
                column = 0;
            } else {
                utf16 += ch.len_utf16();
                column += 1;
            }
        }
        if line == target_line && utf16 == target_column {
            locations[index] = Some(crate::diagnostics::DiagnosticLocation {
                line: line + 1,
                column: column + 1,
            });
        }
    }
    locations
}

#[cfg(test)]
mod provider_state_tests {
    use super::*;
    #[test]
    fn readiness_and_failure_are_exclusive_and_restart_retires_old_errors() {
        let mut service = TexService::default();
        assert!(!service.ready(Provider::Texlab));
        assert!(service.error(Provider::Texlab).is_none());
        *service.provider_mut(Provider::Texlab) = ProviderState::Failed("failed".into());
        assert!(!service.ready(Provider::Texlab));
        assert_eq!(service.error(Provider::Texlab), Some("failed"));
        service.providers.iter_mut().for_each(ProviderState::stop);
        assert_eq!(
            service.error(Provider::Texlab),
            Some("failed"),
            "stopping preserves the last reported failure"
        );
        *service.provider_mut(Provider::Texlab) = ProviderState::Ready;
        assert!(service.ready(Provider::Texlab));
        assert!(service.error(Provider::Texlab).is_none());
        service.providers.iter_mut().for_each(ProviderState::stop);
        assert!(!service.ready(Provider::Texlab));
        service.providers = Default::default();
        assert!(service.error(Provider::Texlab).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiptoptyp_core::document::WindowSessionId;
    pub(super) fn snapshot(root: &std::path::Path, source: &str) -> Snapshot {
        let settings = TexSettings::default();
        Snapshot {
            generation: Generation(0),
            key: DocumentKey::new(WindowSessionId::new(1), 2, 0),
            uri: url::Url::from_file_path(root.join("main.tex"))
                .unwrap()
                .into(),
            source: Arc::from(source),
            root: root.into(),
            tools: TexTools::resolve(&settings),
            settings,
        }
    }
    #[cfg(unix)]
    #[test]
    fn worker_drop_returns_before_busy_cleanup_and_the_worker_still_reaps_its_child() {
        let (snapshots, receiver) = latest_channel();
        let (requests, _requests) = mpsc::sync_channel(1);
        let (release, waiting) = mpsc::channel();
        let (started, ready) = mpsc::channel();
        let (cleaned, cleanup) = mpsc::channel();
        let thread = thread::spawn(move || {
            let _receiver = receiver;
            let mut command = std::process::Command::new("/bin/sh");
            command.args(["-c", "exec /bin/sleep 30"]);
            let mut child = crate::process::OwnedChild::spawn(&mut command).unwrap();
            started.send(child.child_mut().id()).unwrap();
            waiting.recv().unwrap();
            drop(child);
            cleaned.send(()).unwrap();
        });
        let pid = ready.recv_timeout(Duration::from_secs(5)).unwrap();
        let worker = Worker {
            snapshots,
            requests,
            events: Default::default(),
            shutdown: Arc::default(),
            thread: Some(thread),
        };
        let (returned, result) = mpsc::channel();
        let dropping = thread::spawn(move || {
            drop(worker);
            let _ = returned.send(());
        });
        let returned_before_cleanup = result.recv_timeout(Duration::from_secs(2)).is_ok();
        // Always release/join the test threads before asserting a red result.
        release.send(()).unwrap();
        cleanup.recv_timeout(Duration::from_secs(5)).unwrap();
        dropping.join().unwrap();
        assert!(
            matches!(
                nix::sys::wait::waitpid(
                    nix::unistd::Pid::from_raw(pid as i32),
                    Some(nix::sys::wait::WaitPidFlag::WNOHANG)
                ),
                Err(nix::errno::Errno::ECHILD)
            ),
            "the existing worker must reap its owned process after release"
        );
        assert!(
            returned_before_cleanup,
            "dropping a busy TeX service must not wait for worker cleanup on the UI thread"
        );
    }

    #[cfg(unix)]
    #[test]
    fn final_exit_waits_for_retired_worker_and_reaps_its_child() {
        let registry = Arc::new(WorkerCleanup::default());
        let (release, waiting) = mpsc::channel();
        let (started, ready) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut command = std::process::Command::new("/bin/sh");
            command.args(["-c", "exec /bin/sleep 30"]);
            let mut child = crate::process::OwnedChild::spawn(&mut command).unwrap();
            started.send(child.child_mut().id()).unwrap();
            waiting.recv().unwrap();
            drop(child);
        });
        let pid = ready.recv_timeout(Duration::from_secs(5)).unwrap();
        registry.retire(worker);
        let (finishing, entered) = mpsc::channel();
        let (finished, result) = mpsc::channel();
        let exiting = thread::spawn(move || {
            finishing.send(()).unwrap();
            registry.finish();
            finished.send(()).unwrap();
        });
        entered.recv_timeout(Duration::from_secs(5)).unwrap();
        let waited_for_cleanup = matches!(
            result.recv_timeout(Duration::from_millis(100)),
            Err(mpsc::RecvTimeoutError::Timeout)
        );
        release.send(()).unwrap();
        result.recv_timeout(Duration::from_secs(5)).unwrap();
        exiting.join().unwrap();
        assert!(
            waited_for_cleanup,
            "final exit cannot abandon a worker from an already-closed window"
        );
        assert!(
            matches!(
                nix::sys::wait::waitpid(
                    nix::unistd::Pid::from_raw(pid as i32),
                    Some(nix::sys::wait::WaitPidFlag::WNOHANG)
                ),
                Err(nix::errno::Errno::ECHILD)
            ),
            "final exit must finish reaping retired workers' children"
        );
    }

    #[test]
    fn diagnostic_batch_preserves_order_and_rejects_split_surrogates_and_invalid_lines() {
        let positions = [(1, 1), (0, 3), (0, 2), (5, 0), (0, 3), (0, 99)];
        let diagnostics = positions.map(|(line, column)| LspDiagnostic {
            range: tiptoptyp_core::text::LspRange {
                start: LspPosition::new(line, column),
                end: LspPosition::new(line, column),
            },
            severity: None,
            code: None,
            source: None,
            message: String::new(),
            raw: serde_json::Value::Null,
        });
        let locations = diagnostic_locations("é😀 a\r\nβ\n", &diagnostics);
        assert_eq!(
            locations
                .iter()
                .map(|p| p.map(|p| (p.line, p.column)))
                .collect::<Vec<_>>(),
            vec![Some((2, 2)), Some((1, 3)), None, None, Some((1, 3)), None]
        );
    }

    #[test]
    fn reply_identity_rejects_edits_tabs_windows_and_configuration_changes() {
        let project = tempfile::tempdir().unwrap();
        let snapshot = snapshot(project.path(), "text");
        let mut service = TexService {
            current: Some(snapshot.clone()),
            ..Default::default()
        };
        assert!(service.accepts(&snapshot.identity(), snapshot.key));
        for key in [
            DocumentKey::new(snapshot.key.owner, 2, 1),
            DocumentKey::new(snapshot.key.owner, 3, 0),
            DocumentKey::new(WindowSessionId::new(2), 2, 0),
        ] {
            assert!(!service.accepts(&snapshot.identity(), key));
        }
        service.current.as_mut().unwrap().generation = Generation(2);
        assert!(!service.accepts(&snapshot.identity(), snapshot.key));
    }
    #[test]
    #[ignore = "executes the bundled TexLab sidecar"]
    fn real_texlab_protects_punctuated_label_and_reference_diagnostics() {
        let project = tempfile::tempdir().unwrap();
        let source = r"\documentclass{article}
\begin{document}
\section{Test}\label{eq:comma,here} then \ref{eq:comma,here}.
\section{Something}\label{eq:dollar$} then \ref{eq:dollar$}.
\section{Else}\label{eq:\detokenize{N^{p}}} then \ref{eq:\detokenize{N^{p}}}.
😀 \ref{missing_😀$^} and \ref{ordinary-missing}.
\end{document}
";
        let path = project.path().join("main.tex");
        std::fs::write(&path, source).unwrap();
        let mut input = snapshot(project.path(), source);
        input.settings.formatter = Formatter::Disabled;
        input.settings.lint = false;
        let mut service = TexService::default();
        service.synchronize(input, RepaintTarget::test());
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        loop {
            match service.try_recv() {
                Some(Event::Diagnostics {
                    provider: Provider::Texlab,
                    diagnostics,
                    ..
                }) if !diagnostics.is_empty() => {
                    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
                    assert!(
                        diagnostics
                            .iter()
                            .all(|finding| finding.message == "Undefined reference")
                    );
                    let expected = [r"missing_😀$^", "ordinary-missing"];
                    for (finding, key) in diagnostics.iter().zip(expected) {
                        use tiptoptyp_core::text::{ScalarOffset, lsp_position_at_scalar};
                        let start = source[..source.find(key).unwrap()].chars().count();
                        assert_eq!(
                            finding.range.start,
                            lsp_position_at_scalar(source, ScalarOffset::new(start))
                        );
                        assert_eq!(
                            finding.range.end,
                            lsp_position_at_scalar(
                                source,
                                ScalarOffset::new(start + key.chars().count())
                            )
                        );
                    }
                    assert_eq!(std::fs::read_to_string(&path).unwrap(), source);
                    break;
                }
                Some(Event::Failed {
                    provider, message, ..
                }) => panic!("{}: {message}", provider.label()),
                _ => {}
            }
            assert!(
                std::time::Instant::now() < deadline,
                "TexLab diagnostics timed out"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    #[ignore = "executes pinned TexLab, Badness and tex-fmt sidecars"]
    fn real_tex_services_format_complete_hover_and_lint() {
        let project = tempfile::tempdir().unwrap();
        let display = "Untouched Typst prose 😀. $x^{2} + y$ More prose.";
        let projection = crate::embedded_tex::Projection::new(display);
        let source = projection.source.as_str();
        std::fs::write(project.path().join("main.tex"), source).unwrap();
        let mut service = TexService::default();
        let mut input = snapshot(project.path(), source);
        service.synchronize(input.clone(), RepaintTarget::test());
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        let mut saw_lint = false;
        while !service.ready(Provider::Texlab) || !service.ready(Provider::Badness) || !saw_lint {
            while let Some(event) = service.try_recv() {
                match event {
                    Event::Failed {
                        provider, message, ..
                    } => panic!("{}: {message}", provider.label()),
                    Event::Diagnostics {
                        provider: Provider::Badness,
                        ..
                    } => saw_lint = true,
                    _ => {}
                }
            }
            assert!(
                std::time::Instant::now() < deadline,
                "servers did not become ready / publish diagnostics"
            );
            thread::sleep(Duration::from_millis(10));
        }
        service
            .request(RequestKind::Completion {
                position: LspPosition::new(0, 1),
                token: 1,
            })
            .unwrap();
        service
            .request(RequestKind::Hover {
                position: LspPosition::new(0, 16),
                token: 2,
            })
            .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let (mut completed, mut hovered) = (false, false);
        while !completed || !hovered {
            match service.try_recv() {
                Some(Event::Completed { items, .. }) => {
                    assert!(!items.is_empty(), "TexLab supplies command completions");
                    completed = true;
                }
                Some(Event::Hovered { contents, .. }) => {
                    eprintln!(
                        "TexLab hover returned documentation: {}",
                        contents.is_some()
                    );
                    hovered = true;
                }
                Some(Event::RequestFailed { message, .. }) => panic!("{message}"),
                _ => {}
            }
            assert!(
                std::time::Instant::now() < deadline,
                "editor intelligence timed out"
            );
            thread::sleep(Duration::from_millis(10));
        }
        for formatter in [Formatter::Badness, Formatter::TexFmt] {
            if input.settings.formatter != formatter {
                input.settings.formatter = formatter;
                service.synchronize(input.clone(), RepaintTarget::test());
            }
            service.request(RequestKind::Format { token: 17 }).unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            loop {
                match service.try_recv() {
                    Some(Event::Formatted { request, edits }) => {
                        assert!(service.accepts(&request.identity, input.key));
                        assert!(matches!(request.kind, RequestKind::Format { token: 17 }));
                        let result = tiptoptyp_core::text::apply_text_edits(
                            source,
                            &edits,
                            [tiptoptyp_core::text::ScalarOffset::new(0); 2],
                        )
                        .unwrap();
                        assert!(result.text.contains("\\documentclass{article}"));
                        let mapped = projection.formatted_edits(display, &result.text).unwrap();
                        let mapped = tiptoptyp_core::text::apply_text_edits(
                            display,
                            &mapped,
                            [tiptoptyp_core::text::ScalarOffset::new(0); 2],
                        )
                        .unwrap();
                        assert!(mapped.text.starts_with("Untouched Typst prose 😀. $"));
                        assert!(mapped.text.ends_with("$ More prose."));
                        break;
                    }
                    Some(Event::RequestFailed { message, .. }) => panic!("{message}"),
                    _ => {}
                }
                assert!(std::time::Instant::now() < deadline, "formatting timed out");
                thread::sleep(Duration::from_millis(10));
            }
        }
        assert_eq!(
            std::fs::read_to_string(project.path().join("main.tex")).unwrap(),
            source
        );
        service.stop();
    }
}
