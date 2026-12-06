//! Optional LTeX+ grammar worker. All process and protocol work stays off the UI thread.
//!
//! LTeX+ publishes diagnostics without document versions. We therefore run one
//! explicit check at a time and bind its publication to that request's snapshot.
//! Automatic server-side checking is disabled; the latest-slot scheduler supplies
//! live checks without queuing a document for every keystroke.
use crate::{
    diagnostics::{
        Diagnostic, DiagnosticCorrection, DiagnosticLocation, DiagnosticSeverity, DiagnosticSource,
    },
    document::DocumentKey,
    lsp::{protocol, transport},
    process::OwnedChild,
};
use eframe::egui;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io::{BufReader, Read},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};
use tiptoptyp_core::text::{LspPosition, LspRange};

const DEBOUNCE: Duration = Duration::from_millis(300);
const START_TIMEOUT: Duration = Duration::from_secs(60);
const CHECK_TIMEOUT: Duration = Duration::from_secs(120);
const SOURCE_LIMIT: usize = 2 * 1024 * 1024;
const DIAGNOSTIC_LIMIT: usize = 4096;
const ACTION_REQUEST_LIMIT: usize = 32;
const ACTION_RESULT_LIMIT: usize = 512;
const STDERR_LIMIT: usize = 8192;
const COMPACT_JAVA_OPTIONS: &str =
    "-Xms64m -Xmx640m -XX:MinHeapFreeRatio=10 -XX:MaxHeapFreeRatio=20 -XX:+ExitOnOutOfMemoryError";
const EXPANDED_JAVA_OPTIONS: &str =
    "-Xms64m -Xmx1024m -XX:MinHeapFreeRatio=10 -XX:MaxHeapFreeRatio=20 -XX:+ExitOnOutOfMemoryError";
const JAVA_OPTIONS_ENV: [&str; 4] = [
    "JAVA_OPTS",
    "JAVA_TOOL_OPTIONS",
    "JDK_JAVA_OPTIONS",
    "_JAVA_OPTIONS",
];

mod profile;
mod prose;
mod settings;
pub(crate) use settings::LtexSettings;

#[derive(Clone)]
pub(crate) struct LtexSnapshot<Source = Arc<str>> {
    pub(crate) key: DocumentKey,
    pub(crate) uri: String,
    pub(crate) language_id: String,
    pub(crate) writing_language: crate::settings::WritingLanguage,
    pub(crate) personal_dictionary: Arc<str>,
    pub(crate) source: Source,
}
impl<Source> LtexSnapshot<Source> {
    fn same(&self, other: &LtexSnapshot) -> bool {
        self.key == other.key
            && self.uri == other.uri
            && self.language_id == other.language_id
            && self.writing_language == other.writing_language
            && self.personal_dictionary == other.personal_dictionary
    }
}

enum DesiredCheck {
    Pending(LtexSnapshot),
    Served(LtexSnapshot<()>),
}

impl DesiredCheck {
    fn same(&self, other: &LtexSnapshot) -> bool {
        match self {
            Self::Pending(snapshot) => snapshot.same(other),
            Self::Served(identity) => identity.same(other),
        }
    }

    fn snapshot(&self) -> Option<&LtexSnapshot> {
        match self {
            Self::Pending(snapshot) => Some(snapshot),
            Self::Served(_) => None,
        }
    }

    fn park(self) -> Self {
        let Self::Pending(LtexSnapshot {
            key,
            uri,
            language_id,
            writing_language,
            personal_dictionary,
            source: _,
        }) = self
        else {
            return self;
        };
        Self::Served(LtexSnapshot {
            key,
            uri,
            language_id,
            writing_language,
            personal_dictionary,
            source: (),
        })
    }
}
pub(crate) enum LtexEvent {
    Ready,
    Diagnostics {
        key: DocumentKey,
        uri: String,
        diagnostics: Vec<Diagnostic>,
    },
    Error(String),
}
struct Shared {
    desired: Option<DesiredCheck>,
    changed: Instant,
    serial: u64,
    stop: Arc<AtomicBool>,
    ready: bool,
    result: Option<LtexEvent>,
    error: Option<String>,
}
impl Shared {
    fn desired_snapshot(&self) -> Option<&LtexSnapshot> {
        self.desired.as_ref().and_then(DesiredCheck::snapshot)
    }

    fn retire_served_source(&mut self, serial: u64) {
        if self.serial == serial {
            self.desired = self.desired.take().map(DesiredCheck::park);
        }
    }
}
/// One bounded input slot and one result slot; `update` never sends source to a pipe.
pub(crate) struct LtexService {
    shared: Arc<Mutex<Shared>>,
    wake: SyncSender<()>,
    worker: Option<thread::JoinHandle<()>>,
}
impl LtexService {
    pub(crate) fn spawn(settings: LtexSettings, root: PathBuf, context: egui::Context) -> Self {
        let shared = Arc::new(Mutex::new(Shared {
            desired: None,
            changed: Instant::now(),
            serial: 0,
            stop: Arc::default(),
            ready: false,
            result: None,
            error: None,
        }));
        let (wake, receiver) = mpsc::sync_channel(1);
        let worker_shared = shared.clone();
        let worker_wake = wake.clone();
        let worker = thread::Builder::new()
            .name("ltex-grammar".into())
            .spawn(move || {
                if let Err(error) = run(
                    settings,
                    root,
                    &worker_shared,
                    receiver,
                    worker_wake,
                    &context,
                ) {
                    worker_shared.lock().unwrap().error = Some(error);
                    context.request_repaint();
                }
            })
            .expect("LTeX worker thread");
        Self {
            shared,
            wake,
            worker: Some(worker),
        }
    }
    /// Begin all windows' shutdown before waiting on any one worker.
    pub(crate) fn begin_stop(&self) {
        self.shared
            .lock()
            .unwrap()
            .stop
            .store(true, Ordering::Release);
        let _ = self.wake.try_send(());
    }
    /// App-exit cleanup only. Ordinary settings/document changes use nonblocking Drop.
    pub(crate) fn shutdown(mut self) {
        self.begin_stop();
        if let Some(worker) = self.worker.take() {
            crate::process::finish_reader_with_timeout(worker, Duration::from_secs(2));
        }
    }
    pub(crate) fn update(&self, snapshot: LtexSnapshot) {
        let mut shared = self.shared.lock().unwrap();
        if shared
            .desired
            .as_ref()
            .is_some_and(|old| old.same(&snapshot))
        {
            return;
        }
        shared.desired = Some(DesiredCheck::Pending(snapshot));
        // Source keys do not change for a language-only preference edit. An
        // unconsumed publication from its previous language must not become
        // current again; displayed stale diagnostics remain owned by the UI.
        shared.result = None;
        shared.changed = Instant::now();
        shared.serial = shared.serial.wrapping_add(1);
        drop(shared);
        let _ = self.wake.try_send(());
    }
    pub(crate) fn close(&self) {
        let mut shared = self.shared.lock().unwrap();
        shared.desired = None;
        shared.result = None;
        shared.serial = shared.serial.wrapping_add(1);
        drop(shared);
        let _ = self.wake.try_send(());
    }
    pub(crate) fn try_recv(&self) -> Option<LtexEvent> {
        let mut shared = self.shared.lock().unwrap();
        if let Some(error) = shared.error.take() {
            return Some(LtexEvent::Error(error));
        }
        if shared.ready {
            shared.ready = false;
            return Some(LtexEvent::Ready);
        }
        shared.result.take()
    }
}
impl Drop for LtexService {
    fn drop(&mut self) {
        self.begin_stop();
        // No join on the UI thread. The worker owns graceful shutdown and reaping.
    }
}

fn launch_command(
    settings: &LtexSettings,
    root: &std::path::Path,
    prepared: Option<&crate::ltex_resources::Prepared>,
) -> Result<Command, String> {
    let mut command = if let Some(prepared) = prepared {
        let mut command = Command::new(&prepared.program);
        command.env("JAVA_HOME", &prepared.java_home);
        command.env("JAVACMD", prepared.java_home.join("bin/java"));
        command
    } else {
        Command::new(settings.executable.trim())
    };
    command.current_dir(root);
    settings
        .command
        .apply(&mut command)
        .map_err(|error| format!("Invalid LTeX+ command: {error}"))?;
    Ok(command)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BundledHeap {
    Compact,
    Expanded,
}

impl BundledHeap {
    fn expand_after_exhaustion(&mut self, ran_compact: bool, stderr: &str) -> bool {
        // ExitOnOutOfMemoryError reports heap exhaustion on stdout (the LSP
        // pipe) and exits with HotSpot status 3. The guard relays that status
        // to stderr before it retires the process group.
        if *self == Self::Compact
            && ran_compact
            && stderr
                .lines()
                .any(|line| line == "LTeX+ launcher exited with status 3")
        {
            *self = Self::Expanded;
            return true;
        }
        false
    }
}

fn bounded_java_options(
    command: &mut Command,
    bundled: &crate::ltex_resources::Prepared,
    inherited_java_options: bool,
    heap: BundledHeap,
) -> bool {
    let bundled_java = bundled.java_home.join("bin/java");
    if inherited_java_options
        || command.get_envs().any(|(key, value)| match key.to_str() {
            Some("JAVA_HOME") => value != Some(bundled.java_home.as_os_str()),
            Some("JAVACMD") => value != Some(bundled_java.as_os_str()),
            Some(key) => JAVA_OPTIONS_ENV.contains(&key),
            None => false,
        })
    {
        return false;
    }
    command.env(
        "JAVA_OPTS",
        match heap {
            BundledHeap::Compact => COMPACT_JAVA_OPTIONS,
            BundledHeap::Expanded => EXPANDED_JAVA_OPTIONS,
        },
    );
    true
}

#[cfg(unix)]
fn guard_bundled_launcher(command: Command) -> Command {
    // The JVM stays alive when its LSP input closes. The shell and both
    // pipeline ends belong to the private process group OwnedChild creates.
    // Use the shell's exact group ID so an EOF can only retire this launch.
    // If Java closes its input first, cat must let Java report its status.
    const GUARD: &str = r#"
end_group() { /bin/kill -KILL -- "-$$"; }
{ if /bin/cat; then end_group; fi; } | {
    "$@"
    status=$?
    if [ "$status" -ne 0 ]; then printf 'LTeX+ launcher exited with status %s\n' "$status" >&2; fi
    end_group
}
"#;
    let mut guarded = Command::new("/bin/sh");
    guarded
        .args(["-c", GUARD, "tiptoptyp-ltex"])
        .arg(command.get_program())
        .args(command.get_args());
    if let Some(directory) = command.get_current_dir() {
        guarded.current_dir(directory);
    }
    for (key, value) in command.get_envs() {
        if let Some(value) = value {
            guarded.env(key, value);
        } else {
            guarded.env_remove(key);
        }
    }
    guarded
}

#[cfg(target_os = "macos")]
pub(crate) fn validate_bundled() -> Result<(), String> {
    let prepared = crate::ltex_resources::prepare()?;
    let output = launch_command(
        &LtexSettings::default(),
        &std::env::temp_dir(),
        Some(&prepared),
    )?
    .arg("--version")
    .output()
    .map_err(|error| format!("Cannot start bundled LTeX+: {error}"))?;
    let reported: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| "Bundled LTeX+ returned an invalid version response")?;
    if !output.status.success()
        || reported["ltex-ls"].as_str() != Some(crate::ltex_resources::manifest::VERSION)
    {
        return Err("Bundled LTeX+ or its Java runtime failed its version check".into());
    }
    Ok(())
}

struct Session {
    child: Option<OwnedChild>,
    outgoing: Option<SyncSender<Value>>,
    incoming: Option<Receiver<Result<Value, String>>>,
    readers: Vec<thread::JoinHandle<()>>,
    stderr: Arc<Mutex<VecDeque<u8>>>,
    ran_compact_heap: bool,
}
impl Session {
    fn start(
        settings: &LtexSettings,
        root: &std::path::Path,
        wake: SyncSender<()>,
        shared: &Mutex<Shared>,
        heap: BundledHeap,
    ) -> Result<Self, String> {
        let prepared = if settings.mode == crate::settings::ToolMode::Bundled {
            let cancel = shared.lock().unwrap().stop.clone();
            Some(crate::ltex_resources::prepare_with_cancel(&cancel)?)
        } else {
            None
        };
        if shared.lock().unwrap().stop.load(Ordering::Acquire) {
            return Err("LTeX+ start cancelled".into());
        }
        let mut command = launch_command(settings, root, prepared.as_ref())?;
        let ran_bounded_heap = cfg!(unix)
            && prepared.as_ref().is_some_and(|bundled| {
                bounded_java_options(
                    &mut command,
                    bundled,
                    JAVA_OPTIONS_ENV
                        .iter()
                        .any(|key| std::env::var_os(key).is_some()),
                    heap,
                )
            });
        let ran_compact_heap = ran_bounded_heap && heap == BundledHeap::Compact;
        #[cfg(unix)]
        if prepared.is_some() {
            command = guard_bundled_launcher(command);
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = OwnedChild::spawn(&mut command).map_err(|e| format!("Could not start LTeX+: {e}. Restore the bundled app resources or select a custom executable in Settings → Grammar & spelling."))?;
        let mut stdin = child.child_mut().stdin.take().unwrap();
        let stdout = child.child_mut().stdout.take().unwrap();
        let mut stderr_pipe = child.child_mut().stderr.take().unwrap();
        let (outgoing, output) = mpsc::sync_channel::<Value>(8);
        let (input, incoming) = mpsc::sync_channel(8);
        let errors = input.clone();
        let error_wake = wake.clone();
        let writer = thread::spawn(move || {
            for message in output {
                if let Err(error) = transport::write_lsp_message(&mut stdin, &message) {
                    let _ = errors.send(Err(format!("LTeX+ input: {error}")));
                    let _ = error_wake.try_send(());
                    break;
                }
            }
        });
        let reader = thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let message = match transport::read_lsp_message(&mut reader) {
                    Ok(Some(value)) => Ok(value),
                    Ok(None) => Err("LTeX+ closed its output".into()),
                    Err(error) => Err(format!("LTeX+ output: {error}")),
                };
                let stop = message.is_err();
                if input.send(message).is_err() {
                    break;
                }
                let _ = wake.try_send(());
                if stop {
                    break;
                }
            }
        });
        let stderr = Arc::new(Mutex::new(VecDeque::with_capacity(STDERR_LIMIT)));
        let tail = stderr.clone();
        let log_reader = thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            while let Ok(count) = stderr_pipe.read(&mut buffer) {
                if count == 0 {
                    break;
                }
                let mut tail = tail.lock().unwrap();
                let discard = tail
                    .len()
                    .saturating_add(count)
                    .saturating_sub(STDERR_LIMIT);
                tail.drain(..discard);
                tail.extend(&buffer[..count]);
            }
        });
        Ok(Self {
            child: Some(child),
            outgoing: Some(outgoing),
            incoming: Some(incoming),
            readers: vec![reader, writer, log_reader],
            stderr,
            ran_compact_heap,
        })
    }
    fn send(&self, value: Value) -> Result<(), String> {
        self.outgoing
            .as_ref()
            .ok_or("LTeX+ stopped")?
            .try_send(value)
            .map_err(|_| "LTeX+ input is blocked or full".into())
    }
    fn notify(&self, method: &str, params: Value) -> Result<(), String> {
        self.send(json!({"jsonrpc":"2.0","method":method,"params":params}))
    }
    fn shutdown(&mut self) {
        let _ = self.send(json!({"jsonrpc":"2.0","id":0,"method":"shutdown","params":null}));
        let deadline = Instant::now() + Duration::from_millis(250);
        while Instant::now() < deadline {
            if let Ok(Ok(message)) = self
                .incoming
                .as_ref()
                .unwrap()
                .recv_timeout(Duration::from_millis(10))
                && message["id"] == 0
            {
                break;
            }
        }
        let _ = self.notify("exit", Value::Null);
        let deadline = Instant::now() + Duration::from_millis(150);
        while Instant::now() < deadline {
            if self
                .child
                .as_mut()
                .is_none_or(|child| child.try_wait().is_ok_and(|status| status.is_some()))
            {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.outgoing.take();
        self.incoming.take();
        self.child.take();
        for reader in self.readers.drain(..) {
            crate::process::finish_reader_with_timeout(reader, Duration::from_millis(100));
        }
    }
}

struct Pending {
    id: u64,
    serial: u64,
    snapshot: LtexSnapshot,
    prose: Option<prose::TypstProse>,
    oxford_spelling: bool,
    diagnostics: Vec<Value>,
    started: Instant,
    validity: CheckValidity,
    phase: CheckPhase,
}
/// A superseded explicit check must drain to completion: canceling its Java
/// future does not stop unversioned diagnostics. Suggestion requests can cancel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CheckValidity {
    Current,
    Superseded,
}
enum CheckPhase {
    Checking,
    Suggestions {
        document_version: i32,
        remaining: VecDeque<Value>,
        collected: Vec<Value>,
    },
}
impl Pending {
    fn supersede(&mut self) -> bool {
        let cancel_suggestion = self.validity == CheckValidity::Current
            && matches!(self.phase, CheckPhase::Suggestions { .. });
        self.validity = CheckValidity::Superseded;
        cancel_suggestion
    }
    fn checking(&self) -> bool {
        matches!(self.phase, CheckPhase::Checking)
    }
    fn action_version(&self) -> Option<i32> {
        match self.phase {
            CheckPhase::Checking => None,
            CheckPhase::Suggestions {
                document_version, ..
            } => Some(document_version),
        }
    }
}
fn run(
    settings: LtexSettings,
    root: PathBuf,
    shared: &Mutex<Shared>,
    wake: Receiver<()>,
    incoming_wake: SyncSender<()>,
    context: &egui::Context,
) -> Result<(), String> {
    if shared.lock().unwrap().stop.load(Ordering::Acquire) {
        return Ok(());
    }
    settings.validate()?;
    let idle_grace = settings.idle_grace();
    let mut heap = BundledHeap::Compact;
    loop {
        let mut session = Session::start(&settings, &root, incoming_wake.clone(), shared, heap)?;
        let result = run_session(
            &settings,
            &root,
            shared,
            &wake,
            context,
            &mut session,
            idle_grace,
        );
        session.shutdown();
        let ran_compact_heap = session.ran_compact_heap;
        let stderr = Arc::clone(&session.stderr);
        drop(session);
        let end = match result {
            Ok(end) => end,
            Err(message) => {
                let tail = stderr.lock().unwrap().iter().copied().collect::<Vec<_>>();
                let tail = String::from_utf8_lossy(&tail);
                let tail = tail.trim();
                if heap.expand_after_exhaustion(ran_compact_heap, tail) {
                    let (stopped, needs_check, serial) = {
                        let shared = shared.lock().unwrap();
                        (
                            shared.stop.load(Ordering::Acquire),
                            shared.desired_snapshot().is_some(),
                            shared.serial,
                        )
                    };
                    if stopped || !needs_check && !wait_for_new_snapshot(shared, &wake, serial) {
                        return Ok(());
                    }
                    continue;
                }
                return Err(if tail.is_empty() {
                    message
                } else {
                    format!("{message}\n{tail}")
                });
            }
        };
        match end {
            SessionEnd::Parked(serial) => {
                shared.lock().unwrap().retire_served_source(serial);
                if !wait_for_new_snapshot(shared, &wake, serial) {
                    return Ok(());
                }
            }
            SessionEnd::Stopped => return Ok(()),
        }
    }
}

enum SessionEnd {
    Stopped,
    Parked(u64),
}

/// Leave the latest publication owned by the editor. Only a different check
/// can start Java again, including one posted while the old child was exiting.
fn wait_for_new_snapshot(shared: &Mutex<Shared>, wake: &Receiver<()>, served: u64) -> bool {
    loop {
        {
            let shared = shared.lock().unwrap();
            if shared.stop.load(Ordering::Acquire) {
                return false;
            }
            if shared.serial != served && shared.desired_snapshot().is_some() {
                return true;
            }
        }
        if wake.recv().is_err() {
            return false;
        }
    }
}

#[derive(Default)]
enum SessionIdle {
    #[default]
    Serving,
    Quiet {
        serial: u64,
        expires: Instant,
    },
}

impl SessionIdle {
    fn remaining(&mut self, now: Instant, quiet: Option<(u64, Duration)>) -> Option<Duration> {
        let Some((serial, grace)) = quiet else {
            *self = Self::Serving;
            return None;
        };
        let expires = match *self {
            Self::Quiet {
                serial: armed,
                expires,
            } if armed == serial => expires,
            _ => now + grace,
        };
        *self = Self::Quiet { serial, expires };
        Some(expires.saturating_duration_since(now))
    }
}

#[cfg(test)]
mod idle_tests {
    use super::*;

    #[test]
    fn only_a_drained_request_can_age_out_the_session() {
        let start = Instant::now();
        let grace = Duration::from_secs(20);
        let mut idle = SessionIdle::default();
        assert_eq!(idle.remaining(start, Some((1, grace))), Some(grace));
        assert_eq!(
            idle.remaining(start + Duration::from_secs(4), Some((1, grace))),
            Some(Duration::from_secs(16))
        );
        assert_eq!(idle.remaining(start + grace, None), None);
        let enriched = start + grace * 2;
        assert_eq!(idle.remaining(enriched, Some((2, grace))), Some(grace));
        assert_eq!(
            idle.remaining(enriched + grace, Some((2, grace))),
            Some(Duration::ZERO)
        );
        assert_eq!(
            idle.remaining(enriched + grace, Some((3, grace))),
            Some(grace)
        );
    }

    #[test]
    fn retirement_admits_an_edit_during_exit_and_ignores_a_stale_wakeup() {
        let snapshot = LtexSnapshot {
            key: DocumentKey::new(tiptoptyp_core::document::WindowSessionId::new(1), 1, 8),
            uri: "file:///tmp/idle-fixture.tex".into(),
            language_id: "latex".into(),
            writing_language: crate::settings::WritingLanguage::Auto,
            personal_dictionary: Arc::from(""),
            source: Arc::from("Synthetic writing fixture."),
        };
        let (waker, wake) = mpsc::sync_channel(1);
        let shared = Mutex::new(Shared {
            desired: Some(DesiredCheck::Pending(snapshot)),
            changed: Instant::now(),
            serial: 8,
            stop: Arc::default(),
            ready: false,
            result: None,
            error: None,
        });
        waker.try_send(()).unwrap();
        drop(waker);
        assert!(wait_for_new_snapshot(&shared, &wake, 7));
        assert!(!wait_for_new_snapshot(&shared, &wake, 8));
        shared.lock().unwrap().stop.store(true, Ordering::Release);
        assert!(!wait_for_new_snapshot(&shared, &wake, 7));
    }
}

enum WorkerPhase {
    Initializing { started: Instant },
    Ready { opened: Option<LtexSnapshot> },
}
impl WorkerPhase {
    fn is_ready(&self) -> bool {
        matches!(self, Self::Ready { .. })
    }
    fn opened(&self) -> Option<&LtexSnapshot> {
        match self {
            Self::Initializing { .. } => None,
            Self::Ready { opened } => opened.as_ref(),
        }
    }
    fn close_document(&mut self) {
        if let Self::Ready { opened } = self {
            *opened = None;
        }
    }
    fn initialized(&mut self) {
        if !self.is_ready() {
            *self = Self::Ready { opened: None };
        }
    }
    fn open_document(&mut self, snapshot: LtexSnapshot) {
        let Self::Ready { opened } = self else {
            panic!("LTeX+ document synchronization requires initialization");
        };
        *opened = Some(snapshot);
    }
    fn timed_out(&self) -> bool {
        matches!(self, Self::Initializing { started } if started.elapsed() > START_TIMEOUT)
    }
}
fn run_session(
    settings: &LtexSettings,
    root: &std::path::Path,
    shared: &Mutex<Shared>,
    wake: &Receiver<()>,
    context: &egui::Context,
    session: &mut Session,
    idle_grace: Option<Duration>,
) -> Result<SessionEnd, String> {
    let root_uri = url::Url::from_directory_path(root)
        .map_err(|()| "Invalid LTeX+ workspace path")?
        .to_string();
    session.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "processId":std::process::id(),"rootUri":root_uri,"workspaceFolders":[{"uri":root_uri,"name":"Writing workspace"}],
        "clientInfo":{"name":"tiptoptyp"},"locale":"en",
        "capabilities":{"general":{"positionEncodings":["utf-16"]},"workspace":{"configuration":true},"textDocument":{"publishDiagnostics":{"versionSupport":true},"codeAction":{"codeActionLiteralSupport":{"codeActionKind":{"valueSet":["quickfix"]}}}}},
        "initializationOptions":{"customCapabilities":{"workspaceSpecificConfiguration":true}}
    }}))?;
    let mut phase = WorkerPhase::Initializing {
        started: Instant::now(),
    };
    let mut configuration = settings.effective_configuration();
    let mut next_id = 2u64;
    let mut last_serial = 0;
    let mut version = 0i32;
    let mut pending: Option<Pending> = None;
    let mut idle = SessionIdle::default();
    loop {
        let (stop, desired, serial, changed) = {
            let shared = shared.lock().unwrap();
            (
                shared.stop.load(Ordering::Acquire),
                shared.desired_snapshot().cloned(),
                shared.serial,
                shared.changed,
            )
        };
        if stop {
            return Ok(SessionEnd::Stopped);
        }
        if phase.timed_out() {
            return Err("LTeX+ initialization timed out".into());
        }
        if let Some(status) = session
            .child
            .as_mut()
            .map(|child| child.try_wait())
            .transpose()
            .map_err(|e| e.to_string())?
            .flatten()
        {
            return Err(format!("LTeX+ exited with {status}"));
        }
        if let Some(check) = &mut pending {
            if check.serial != serial && check.validity == CheckValidity::Current {
                // A canceled CompletableFuture may reply before its Java task
                // stops publishing unversioned diagnostics. Drain explicit
                // checks to their normal completion; only action requests are
                // safe to cancel because they never publish diagnostics.
                if check.supersede() {
                    session.notify("$/cancelRequest", json!({"id":check.id}))?;
                }
            }
            if check.started.elapsed() > CHECK_TIMEOUT {
                return Err("LTeX+ grammar check timed out".into());
            }
        }
        if phase.is_ready()
            && pending.is_none()
            && serial != last_serial
            && (desired.is_none() || changed.elapsed() >= DEBOUNCE)
        {
            if let Some(old) = phase.opened()
                && desired.as_ref().is_none_or(|new| {
                    old.uri != new.uri || !crate::diagnostics::same_document(old.key, new.key)
                })
            {
                session.notify(
                    "textDocument/didClose",
                    json!({"textDocument":{"uri":old.uri}}),
                )?;
                phase.close_document();
            }
            last_serial = serial;
            if let Some(snapshot) = desired {
                if snapshot.source.len() > SOURCE_LIMIT {
                    return Err(
                        "LTeX+ live checking is limited to documents smaller than 2 MiB".into(),
                    );
                }
                if !matches!(snapshot.language_id.as_str(), "latex" | "typst" | "bibtex") {
                    return Err("LTeX+ supports LaTeX, BibTeX and Typst documents here".into());
                }
                // Each explicit check pulls workspace configuration. Change
                // only that reply: didChangeConfiguration would trigger an
                // extra unversioned server check, even in manual mode.
                configuration = settings.configuration_for_snapshot(&snapshot);
                let id = next_id;
                next_id += 1;
                let prose = (snapshot.language_id == "typst")
                    .then(|| prose::TypstProse::new(&snapshot.source));
                let text = prose
                    .as_ref()
                    .map_or(snapshot.source.as_ref(), |prose| prose.text.as_str());
                session.send(json!({"jsonrpc":"2.0","id":id,"method":"workspace/executeCommand","params":{"command":"_ltex.checkDocument","arguments":[{"uri":snapshot.uri,"codeLanguageId":snapshot.language_id,"text":text}]}}))?;
                pending = Some(Pending {
                    id,
                    serial,
                    snapshot,
                    prose,
                    oxford_spelling: settings.oxford_spelling,
                    diagnostics: Vec::new(),
                    started: Instant::now(),
                    validity: CheckValidity::Current,
                    phase: CheckPhase::Checking,
                });
            }
        }
        for _ in 0..16 {
            let message = match session.incoming.as_ref().unwrap().try_recv() {
                Ok(message) => message?,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => return Err("LTeX+ protocol stopped unexpectedly".into()),
            };
            if let Some(method) = message["method"].as_str() {
                if let Some(id) = message.get("id") {
                    let result = match method {
                        "workspace/configuration" | "ltex/workspaceSpecificConfiguration" => {
                            configuration_response(&configuration, &message["params"])
                        }
                        "workspace/workspaceFolders" => {
                            json!([{"uri":root_uri,"name":"Writing workspace"}])
                        }
                        "client/registerCapability"
                        | "client/unregisterCapability"
                        | "window/workDoneProgress/create" => Value::Null,
                        _ => {
                            session.send(json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unsupported client method"}}))?;
                            continue;
                        }
                    };
                    session.send(json!({"jsonrpc":"2.0","id":id,"result":result}))?;
                } else if method == "textDocument/publishDiagnostics"
                    && let Some(check) = &mut pending
                    && check.checking()
                    && message["params"]["uri"].as_str() == Some(&check.snapshot.uri)
                    && let Some(diagnostics) = message["params"]["diagnostics"].as_array()
                {
                    check.diagnostics =
                        diagnostics.iter().take(DIAGNOSTIC_LIMIT).cloned().collect();
                }
                continue;
            }
            if message["id"] == 1 {
                if let Some(error) = message.get("error") {
                    return Err(protocol::rpc_error_message(error));
                }
                protocol::validate_position_encoding(&message["result"]["capabilities"])?;
                session.notify("initialized", json!({}))?;
                phase.initialized();
                shared.lock().unwrap().ready = true;
                context.request_repaint();
                continue;
            }
            if !pending
                .as_ref()
                .is_some_and(|check| message["id"].as_u64() == Some(check.id))
            {
                continue;
            }
            let mut check = pending.take().unwrap();
            let current = shared.lock().unwrap().serial == check.serial;
            if !current || check.validity == CheckValidity::Superseded {
                continue;
            }
            if let CheckPhase::Suggestions { collected, .. } = &mut check.phase {
                collect_actions(collected, &message["result"]);
                if collected.len() < ACTION_RESULT_LIMIT
                    && request_next_action(&mut check, &mut next_id, session)?
                {
                    pending = Some(check);
                } else {
                    let CheckPhase::Suggestions { collected, .. } = &mut check.phase else {
                        unreachable!("suggestion completion retains its phase");
                    };
                    let actions = Value::Array(std::mem::take(collected));
                    publish(shared, context, &check, &actions);
                }
                continue;
            }
            if let Some(error) = message.get("error") {
                return Err(format!(
                    "LTeX+ check failed: {}",
                    protocol::rpc_error_message(error)
                ));
            }
            if message["result"]["success"] != true {
                return Err("LTeX+ did not complete its grammar check".into());
            }
            // Publish immediately; enrich this same snapshot with suggestions later.
            let action_diagnostics = publish(shared, context, &check, &Value::Null);
            if !action_diagnostics.is_empty() {
                // The first explicit check pulls manual mode before any didOpen.
                // LTeX otherwise starts with automatic edit checking and publishes
                // an untagged result, even if didChangeConfiguration was sent.
                version = version
                    .checked_add(1)
                    .ok_or("LTeX+ document version exhausted")?;
                let text = check
                    .prose
                    .as_ref()
                    .map_or(check.snapshot.source.as_ref(), |prose| prose.text.as_str());
                if phase.opened().is_none() {
                    session.notify("textDocument/didOpen", json!({"textDocument":{"uri":check.snapshot.uri,"languageId":check.snapshot.language_id,"version":version,"text":text}}))?;
                } else {
                    session.notify("textDocument/didChange", json!({"textDocument":{"uri":check.snapshot.uri,"version":version},"contentChanges":[{"text":text}]}))?;
                }
                phase.open_document(check.snapshot.clone());

                check.phase = CheckPhase::Suggestions {
                    document_version: version,
                    remaining: action_diagnostics,
                    collected: Vec::new(),
                };
                request_next_action(&mut check, &mut next_id, session)?;
                pending = Some(check);
            }
        }
        let quiescent =
            phase.is_ready() && pending.is_none() && shared.lock().unwrap().serial == last_serial;
        let quiet = idle_grace
            .filter(|_| quiescent)
            .map(|grace| (last_serial, grace));
        let delay = match idle.remaining(Instant::now(), quiet) {
            Some(remaining) if remaining.is_zero() => return Ok(SessionEnd::Parked(last_serial)),
            Some(remaining) => remaining,
            None if quiescent => Duration::from_secs(1),
            None => Duration::from_millis(20),
        };
        let _ = wake.recv_timeout(delay);
    }
}

fn collect_actions(collected: &mut Vec<Value>, response: &Value) {
    if let Some(actions) = response.as_array() {
        let remaining = ACTION_RESULT_LIMIT.saturating_sub(collected.len());
        collected.extend(actions.iter().take(remaining).cloned());
    }
}

/// Each request targets one visible finding. LTeX otherwise offers only bulk
/// "all selected matches" actions, which cannot be split into safe choices.
fn request_next_action(
    check: &mut Pending,
    next_id: &mut u64,
    session: &Session,
) -> Result<bool, String> {
    let CheckPhase::Suggestions { remaining, .. } = &mut check.phase else {
        return Ok(false);
    };
    let Some(diagnostic) = remaining.pop_front() else {
        return Ok(false);
    };
    let id = *next_id;
    *next_id += 1;
    session.send(json!({"jsonrpc":"2.0","id":id,"method":"textDocument/codeAction","params":{"textDocument":{"uri":check.snapshot.uri},"range":diagnostic["range"],"context":{"diagnostics":[diagnostic],"only":["quickfix"]}}}))?;
    check.id = id;
    // `started` belongs to the whole check/batch, never to an individual action.
    Ok(true)
}

fn visible_action_diagnostics(
    snapshot: &LtexSnapshot,
    raw: &[Value],
    visible: &[Diagnostic],
) -> VecDeque<Value> {
    let visible: BTreeSet<_> = visible
        .iter()
        .filter_map(|diagnostic| diagnostic.correction.as_ref())
        .map(|correction| {
            (
                correction.range.start,
                correction.range.end,
                correction.rule.as_deref(),
            )
        })
        .collect();
    if visible.is_empty() {
        return VecDeque::new();
    }
    let parsed: Vec<_> = raw
        .iter()
        .filter_map(|raw| protocol::parse_diagnostic(raw).map(|diagnostic| (raw, diagnostic)))
        .collect();
    let index = SourceIndex::new(
        &snapshot.source,
        parsed
            .iter()
            .flat_map(|(_, diagnostic)| [diagnostic.range.start, diagnostic.range.end]),
    );
    parsed
        .into_iter()
        .filter_map(|(raw, diagnostic)| {
            let (_, start, _) = index.position(diagnostic.range.start)?;
            let (_, end, _) = index.position(diagnostic.range.end)?;
            let rule = diagnostic.code.map(|code| {
                code.as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| code.to_string())
            });
            visible
                .contains(&(start, end, rule.as_deref()))
                .then(|| raw.clone())
        })
        .take(ACTION_REQUEST_LIMIT)
        .collect()
}

fn publish(
    shared: &Mutex<Shared>,
    context: &egui::Context,
    check: &Pending,
    actions: &Value,
) -> VecDeque<Value> {
    let diagnostics = convert_diagnostics_with_prose(
        &check.snapshot,
        &check.diagnostics,
        actions,
        check.action_version(),
        check.prose.as_ref(),
        check.oxford_spelling,
    );
    let action_diagnostics = if check.checking() {
        visible_action_diagnostics(&check.snapshot, &check.diagnostics, &diagnostics)
    } else {
        VecDeque::new()
    };
    let mut shared = shared.lock().unwrap();
    if shared.serial == check.serial && !shared.stop.load(Ordering::Acquire) {
        shared.result = Some(LtexEvent::Diagnostics {
            key: check.snapshot.key,
            uri: check.snapshot.uri.clone(),
            diagnostics,
        });
        drop(shared);
        context.request_repaint();
    }
    action_diagnostics
}
fn configuration_response(settings: &Value, params: &Value) -> Value {
    Value::Array(
        params["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|item| {
                        let section = item["section"].as_str().unwrap_or("");
                        if section.is_empty() {
                            return json!({"ltex":settings});
                        }
                        if section == "ltex" {
                            return settings.clone();
                        }
                        section
                            .strip_prefix("ltex.")
                            .and_then(|path| {
                                path.split('.')
                                    .try_fold(settings, |value, part| value.get(part))
                            })
                            .cloned()
                            .unwrap_or(Value::Null)
                    })
                    .collect()
            })
            .unwrap_or_default(),
    )
}
/// Resolve sorted UTF-16 endpoints in one forward scan, even when thousands
/// of diagnostics share one very long line. Invalid positions are never clamped.
type SourceCoordinates = (usize, usize, usize); // byte offset, scalar offset, one-based column
struct SourceIndex {
    positions: BTreeMap<(u32, u32), Option<SourceCoordinates>>,
    #[cfg(test)]
    scanned_scalars: usize,
}
impl SourceIndex {
    fn new(source: &str, positions: impl IntoIterator<Item = LspPosition>) -> Self {
        let mut positions: BTreeMap<_, _> = positions
            .into_iter()
            .map(|p| ((p.line.get(), p.character.get()), None))
            .collect();
        let mut chars = source.char_indices().peekable();
        let (mut line, mut utf16, mut scalar, mut column, mut byte) =
            (0u32, 0u32, 0usize, 1usize, 0usize);
        for (&target, result) in &mut positions {
            while (line, utf16) < target {
                let Some((at, ch)) = chars.next() else {
                    break;
                };
                byte = at + ch.len_utf8();
                scalar += 1;
                if ch == '\n' {
                    line += 1;
                    utf16 = 0;
                    column = 1;
                } else {
                    utf16 += ch.len_utf16() as u32;
                    column += 1;
                }
            }
            if (line, utf16) == target {
                *result = Some((byte, scalar, column));
            }
        }
        Self {
            positions,
            #[cfg(test)]
            scanned_scalars: scalar,
        }
    }
    fn position(&self, position: LspPosition) -> Option<(usize, usize, usize)> {
        self.positions
            .get(&(position.line.get(), position.character.get()))
            .copied()
            .flatten()
    }
}
type RangeKey = (u32, u32, u32, u32);
fn range_key(range: LspRange) -> RangeKey {
    (
        range.start.line.get(),
        range.start.character.get(),
        range.end.line.get(),
        range.end.character.get(),
    )
}
/// Only independent, complete quick fixes may become per-diagnostic choices.
/// Splitting a multi-edit action loses its atomic semantics, even in one file.
fn single_action_edit<'a>(uri: &str, version: Option<i32>, action: &'a Value) -> Option<&'a Value> {
    let action = action.as_object()?;
    if action.contains_key("disabled") || action.contains_key("command") {
        return None;
    }
    if let Some(kind) = action.get("kind") {
        let kind = kind.as_str()?;
        if kind != "quickfix" && !kind.starts_with("quickfix.") {
            return None;
        }
    }
    let edit = action.get("edit")?.as_object()?;
    if edit.contains_key("changeAnnotations") {
        return None;
    }
    let edits = match (edit.get("documentChanges"), edit.get("changes")) {
        (Some(changes), None) => {
            let [change] = changes.as_array()?.as_slice() else {
                return None;
            };
            let change = change.as_object()?;
            if change.contains_key("kind") {
                return None;
            }
            let document = change.get("textDocument")?.as_object()?;
            if document.get("uri")?.as_str()? != uri {
                return None;
            }
            if let Some(requested) = document.get("version")
                && !requested.is_null()
                && !version.is_some_and(|version| requested.as_i64() == Some(i64::from(version)))
            {
                return None;
            }
            change.get("edits")?.as_array()?
        }
        (None, Some(changes)) => {
            let changes = changes.as_object()?;
            if changes.len() != 1 {
                return None;
            }
            changes.get(uri)?.as_array()?
        }
        _ => return None,
    };
    let [edit] = edits.as_slice() else {
        return None;
    };
    let edit = edit.as_object()?;
    if edit.contains_key("annotationId") {
        return None;
    }
    // Return the original value, without reconstructing or partially copying it.
    edits.first()
}

fn action_replacements(
    uri: &str,
    actions: &Value,
    version: Option<i32>,
) -> BTreeMap<RangeKey, Vec<String>> {
    let mut by_range: BTreeMap<RangeKey, Vec<String>> = BTreeMap::new();
    if let Some(actions) = actions.as_array() {
        for action in actions {
            let Some(edit) = single_action_edit(uri, version, action) else {
                continue;
            };
            let (Some(range), Some(text)) = (
                edit.get("range")
                    .and_then(|v| serde_json::from_value::<LspRange>(v.clone()).ok()),
                edit["newText"].as_str(),
            ) else {
                continue;
            };
            if (range.end.line.get(), range.end.character.get())
                < (range.start.line.get(), range.start.character.get())
                || text.len() > SOURCE_LIMIT
            {
                continue;
            }
            let replacements = by_range.entry(range_key(range)).or_default();
            if replacements.len() < 32 && !replacements.iter().any(|old| old == text) {
                replacements.push(text.to_owned());
            }
        }
    }
    by_range
}
#[cfg(test)]
fn convert_diagnostics(
    snapshot: &LtexSnapshot,
    raw: &[Value],
    actions: &Value,
    version: Option<i32>,
) -> Vec<Diagnostic> {
    let prose = (snapshot.language_id == "typst").then(|| prose::TypstProse::new(&snapshot.source));
    convert_diagnostics_with_prose(snapshot, raw, actions, version, prose.as_ref(), false)
}

fn convert_diagnostics_with_prose(
    snapshot: &LtexSnapshot,
    raw: &[Value],
    actions: &Value,
    version: Option<i32>,
    prose: Option<&prose::TypstProse>,
    oxford_spelling: bool,
) -> Vec<Diagnostic> {
    let parsed = raw
        .iter()
        .filter_map(protocol::parse_diagnostic)
        .collect::<Vec<_>>();
    let index = SourceIndex::new(
        &snapshot.source,
        parsed.iter().flat_map(|d| [d.range.start, d.range.end]),
    );
    let replacements = action_replacements(&snapshot.uri, actions, version);
    parsed
        .into_iter()
        .filter_map(|lsp| {
            let (start_byte, start_scalar, column) = index.position(lsp.range.start)?;
            let (end_byte, end_scalar, _) = index.position(lsp.range.end)?;
            if end_byte < start_byte {
                return None;
            }
            if prose.is_some_and(|prose| !prose.admits(start_scalar, end_scalar)) {
                return None;
            }
            let rule = lsp.code.as_ref().map(|code| {
                code.as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| code.to_string())
            });
            let mut replacements = replacements
                .get(&range_key(lsp.range))
                .cloned()
                .unwrap_or_default();
            let original = &snapshot.source[start_byte..end_byte];
            if rule.as_deref().is_some_and(|rule| {
                (!oxford_spelling && rule.starts_with("OXFORD_SPELLING"))
                    || (rule.starts_with("MORFOLOGIK_RULE_") && prose::mathematical_name(original))
            }) {
                return None;
            }
            if original.contains(if snapshot.language_id != "typst" {
                &['\\', '{', '}', '$'][..]
            } else {
                &['#', '[', ']', '$', '*', '_'][..]
            }) {
                replacements.clear();
            }
            let mut correction = DiagnosticCorrection::new(
                start_scalar..end_scalar,
                snapshot.source[start_byte..end_byte].to_owned(),
                rule.clone(),
                None,
                replacements,
            );
            correction.document = Some(snapshot.key);
            let severity = match lsp.severity {
                Some(protocol::DiagnosticSeverity::Error) => DiagnosticSeverity::Error,
                Some(protocol::DiagnosticSeverity::Warning) => DiagnosticSeverity::Warning,
                Some(protocol::DiagnosticSeverity::Hint) => DiagnosticSeverity::Help,
                _ => DiagnosticSeverity::Note,
            };
            Some(Diagnostic {
                provider: Some("LTeX+".into()),
                severity,
                source: DiagnosticSource::Main,
                location: Some(DiagnosticLocation {
                    line: lsp.range.start.line.get() as usize + 1,
                    column,
                }),
                message: lsp.message,
                details: rule
                    .as_ref()
                    .map(|rule| vec![format!("Code: {rule}")])
                    .unwrap_or_default(),
                correction: Some(correction),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
