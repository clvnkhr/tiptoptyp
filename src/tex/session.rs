//! Concrete stdio sessions for TexLab and Badness. Never operates the editor.
use super::{Event, Provider, Request, RequestKind, Snapshot, texlab_labels};
use crate::{
    lsp::{protocol, transport},
    private_workspace::PrivateWorkspace,
    process::OwnedChild,
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::BufReader,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
    time::{Duration, Instant},
};

const MAX_PENDING: usize = 16;
const PIPE_LIMIT: usize = 8;
const TIMEOUT: Duration = Duration::from_secs(15);

/// Protocol readiness owns its negotiated synchronization mode and the exact
/// opened source. A document cannot be represented as open before initialize.
#[derive(Debug)]
enum SessionPhase {
    Initializing {
        started: Instant,
    },
    Ready {
        synchronization: Synchronization,
        document: Option<OpenDocument>,
    },
}
#[derive(Clone, Copy, Debug)]
enum Synchronization {
    Full,
    Incremental,
}
#[derive(Debug)]
struct OpenDocument {
    identity: super::Identity,
    source: std::sync::Arc<str>,
    projection: Option<texlab_labels::Projection>,
}
impl OpenDocument {
    fn new(snapshot: &Snapshot, provider: Provider) -> Self {
        let projection = (provider == Provider::Texlab)
            .then(|| texlab_labels::Projection::new(&snapshot.source))
            .flatten();
        let source = projection.as_ref().map_or_else(
            || snapshot.source.clone(),
            |projection| projection.source.clone(),
        );
        Self {
            identity: snapshot.identity(),
            source,
            projection,
        }
    }
}
impl SessionPhase {
    fn is_ready(&self) -> bool {
        matches!(self, Self::Ready { .. })
    }
    fn timed_out(&self) -> bool {
        matches!(self, Self::Initializing { started } if started.elapsed() > TIMEOUT)
    }
    fn opened(&self) -> Option<&OpenDocument> {
        match self {
            Self::Ready { document, .. } => document.as_ref(),
            Self::Initializing { .. } => None,
        }
    }
    fn initialized(&mut self, incremental: bool) {
        let synchronization = if incremental {
            Synchronization::Incremental
        } else {
            Synchronization::Full
        };
        match self {
            Self::Initializing { .. } => {
                *self = Self::Ready {
                    synchronization,
                    document: None,
                };
            }
            Self::Ready {
                synchronization: mode,
                ..
            } => *mode = synchronization,
        }
    }
    fn close_document(&mut self) {
        if let Self::Ready { document, .. } = self {
            *document = None;
        }
    }
    fn open_document(&mut self, opened: OpenDocument) {
        let Self::Ready { document, .. } = self else {
            panic!("TeX document synchronization requires an initialized session");
        };
        *document = Some(opened);
    }
    fn change<'a>(&'a self, source: &'a str) -> protocol::ContentChange<'a> {
        match self {
            Self::Ready {
                synchronization: Synchronization::Incremental,
                document: Some(previous),
            } => protocol::ContentChange::between(&previous.source, source),
            _ => protocol::ContentChange::full(source),
        }
    }
}

pub(super) struct Session {
    child: OwnedChild,
    outgoing: Option<SyncSender<Value>>,
    incoming: Option<Receiver<Result<Value, String>>>,
    readers: Vec<thread::JoinHandle<()>>,
    _directory: tempfile::TempDir,
    log: std::path::PathBuf,
    provider: Provider,
    phase: SessionPhase,
    last_health_check: Instant,
    next_id: u64,
    pending: HashMap<u64, (Request, Instant)>,
    snapshot: Snapshot,
}
impl Session {
    pub(super) fn start(provider: Provider, snapshot: &Snapshot) -> Result<Self, String> {
        let resolution = match provider {
            Provider::Texlab => &snapshot.tools.texlab,
            Provider::Badness => &snapshot.tools.badness,
        };
        if !resolution.is_available() {
            return Err(format!(
                "{} is unavailable; choose its executable in Settings → TeX tools",
                provider.label()
            ));
        }
        let directory = PrivateWorkspace::open(&snapshot.root)
            .and_then(|p| p.temp_dir("tex-lsp-"))
            .map_err(|e| e.to_string())?;
        let log = directory.path().join("stderr.log");
        let mut command = Command::new(&resolution.program);
        command.current_dir(&snapshot.root);
        resolution
            .command
            .apply(&mut command)
            .map_err(|e| e.to_string())?;
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(File::create(&log).map_err(|e| e.to_string())?);
        let mut child = OwnedChild::spawn(&mut command)
            .map_err(|e| format!("Could not start {}: {e}", provider.label()))?;
        let stdin = child.child_mut().stdin.take().unwrap();
        let stdout = child.child_mut().stdout.take().unwrap();
        let (outgoing, writer_rx) = mpsc::sync_channel(PIPE_LIMIT);
        let (reader_tx, incoming) = mpsc::sync_channel(PIPE_LIMIT);
        let error_tx = reader_tx.clone();
        let writer = thread::spawn(move || {
            let mut stdin = stdin;
            for message in writer_rx {
                if let Err(error) = transport::write_lsp_message(&mut stdin, &message) {
                    let _ = error_tx.send(Err(error.to_string()));
                    break;
                }
            }
        });
        let reader = thread::spawn(move || {
            let mut stdout = BufReader::new(stdout);
            loop {
                let message = match transport::read_lsp_message(&mut stdout) {
                    Ok(Some(message)) => Ok(message),
                    Ok(None) => Err("Language server closed its output".into()),
                    Err(error) => Err(error.to_string()),
                };
                let stop = message.is_err();
                if reader_tx.send(message).is_err() || stop {
                    break;
                }
            }
        });
        let mut session = Self {
            child,
            outgoing: Some(outgoing),
            incoming: Some(incoming),
            readers: vec![writer, reader],
            _directory: directory,
            log,
            provider,
            phase: SessionPhase::Initializing {
                started: Instant::now(),
            },
            last_health_check: Instant::now(),
            next_id: 2,
            pending: HashMap::new(),
            snapshot: snapshot.clone(),
        };
        let root = url::Url::from_directory_path(&snapshot.root)
            .map_err(|()| "Invalid TeX workspace path")?
            .to_string();
        session.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "processId":std::process::id(),"rootUri":root,
            "workspaceFolders":[{"uri":root,"name":"TeX workspace"}],
            "clientInfo":{"name":"tiptoptyp"},
            "capabilities":{
                "general":{"positionEncodings":["utf-16"]},
                "workspace":{"configuration":true,"workspaceFolders":true},
                "textDocument":{"publishDiagnostics":{"versionSupport":true},"hover":{"contentFormat":["markdown","plaintext"]},"completion":{"completionItem":{"snippetSupport":true,"documentationFormat":["markdown","plaintext"]}}}
            },"initializationOptions":configuration(provider, &snapshot.settings)
        }}))?;
        Ok(session)
    }
    fn send(&mut self, value: Value) -> Result<(), String> {
        self.outgoing
            .as_ref()
            .ok_or("Language server stopped")?
            .try_send(value)
            .map_err(|_| "Language server input is blocked or full".into())
    }
    fn notify(&mut self, method: &str, params: Value) -> Result<(), String> {
        self.send(json!({"jsonrpc":"2.0","method":method,"params":params}))
    }
    pub(super) fn sync(&mut self, snapshot: &Snapshot) -> Result<Vec<Event>, String> {
        // Drain before advancing provenance: an unversioned publication already
        // in the mailbox belongs to the source the server had before didChange.
        // The mailbox holds at most PIPE_LIMIT entries and poll drains that many,
        // so no notification admitted before this drain is relabeled as newer.
        // Unversioned responses arriving later cannot prove their source revision.
        let mut events = if self.snapshot.identity() != snapshot.identity() {
            self.poll()?
        } else {
            Vec::new()
        };
        self.snapshot = snapshot.clone();
        if !self.phase.is_ready() {
            return Ok(events);
        }
        let version = snapshot.version();
        if self
            .phase
            .opened()
            .is_some_and(|opened| opened.identity == snapshot.identity())
        {
            return Ok(events);
        }
        // Old interactive replies must not accumulate while the source changes.
        for id in self.pending.keys().copied().collect::<Vec<_>>() {
            self.notify("$/cancelRequest", json!({"id":id}))?;
        }
        self.pending.clear();
        if let Some(old) = self.phase.opened()
            && (old.identity.uri != snapshot.uri
                || old.identity.key.owner != snapshot.key.owner
                || old.identity.key.epoch != snapshot.key.epoch)
        {
            self.notify(
                "textDocument/didClose",
                json!({"textDocument":{"uri":old.identity.uri}}),
            )?;
            self.phase.close_document();
        }
        let opened = OpenDocument::new(snapshot, self.provider);
        if self.phase.opened().is_none() {
            self.notify("textDocument/didOpen", json!({"textDocument":{"uri":snapshot.uri,"languageId":"latex","version":version,"text":opened.source}}))?;
        } else {
            let change = self.phase.change(&opened.source);
            self.notify("textDocument/didChange", json!({"textDocument":{"uri":snapshot.uri,"version":version},"contentChanges":[change]}))?;
        }
        self.phase.open_document(opened);
        // Readiness belongs to this reusable server session, rather than its
        // previous document. After didOpen/didChange succeeds, a just-initialized
        // session is ready for the new tab too. Source-bound replies stay old.
        for event in &mut events {
            if let Event::Ready {
                snapshot: ready, ..
            } = event
            {
                *ready = snapshot.identity();
            }
        }
        Ok(events)
    }
    pub(super) fn request(&mut self, request: Request) -> Result<(), String> {
        if !self.phase.is_ready() {
            return Err(format!("{} is still starting", self.provider.label()));
        }
        if !request.matches(&self.snapshot) {
            return Ok(());
        }
        // At most one in-flight request of each kind per document.
        let obsolete = self
            .pending
            .iter()
            .filter(|(_, (old, _))| {
                std::mem::discriminant(&old.kind) == std::mem::discriminant(&request.kind)
            })
            .map(|(id, _)| *id)
            .collect::<Vec<_>>();
        for id in obsolete {
            self.notify("$/cancelRequest", json!({"id":id}))?;
            self.pending.remove(&id);
        }
        if self.pending.len() >= MAX_PENDING {
            return Err("Too many outstanding TeX requests".into());
        }
        let (method, params) = match request.kind {
            RequestKind::Format { .. } => (
                "textDocument/formatting",
                formatting_params(self.provider, &self.snapshot.uri, &self.snapshot.settings),
            ),
            RequestKind::Completion { position, .. } => (
                "textDocument/completion",
                protocol::completion_document_params(&self.snapshot.uri, position),
            ),
            RequestKind::Hover { position, .. } => (
                "textDocument/hover",
                protocol::hover_document_params(&self.snapshot.uri, position),
            ),
        };
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))?;
        self.pending.insert(id, (request, Instant::now()));
        Ok(())
    }
    fn label_projection(&self) -> Option<&texlab_labels::Projection> {
        self.phase.opened()?.projection.as_ref()
    }

    pub(super) fn poll(&mut self) -> Result<Vec<Event>, String> {
        let mut events = Vec::new();
        if self.phase.timed_out() {
            return Err(format!(
                "{} initialization timed out",
                self.provider.label()
            ));
        }
        if self.last_health_check.elapsed() >= Duration::from_secs(2) {
            self.last_health_check = Instant::now();
            if fs::metadata(&self.log).is_ok_and(|m| m.len() > 8 * 1024 * 1024) {
                return Err(format!("{} exceeded its log limit", self.provider.label()));
            }
        }
        for _ in 0..PIPE_LIMIT {
            let message = match self.incoming.as_ref().unwrap().try_recv() {
                Ok(message) => message?,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => return Err(format!("{} stopped unexpectedly", self.provider.label())),
            };
            if let Some(method) = message["method"].as_str() {
                if let Some(id) = message.get("id") {
                    let result = match method {
                        "workspace/configuration" => configuration_response(
                            self.provider,
                            &self.snapshot.settings,
                            &message["params"],
                        ),
                        "workspace/workspaceFolders" => {
                            json!([{"uri":url::Url::from_directory_path(&self.snapshot.root).ok().map(|u| u.to_string()),"name":"TeX workspace"}])
                        }
                        "client/registerCapability"
                        | "client/unregisterCapability"
                        | "window/workDoneProgress/create" => Value::Null,
                        _ => {
                            self.send(json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unsupported client method"}}))?;
                            continue;
                        }
                    };
                    self.send(json!({"jsonrpc":"2.0","id":id,"result":result}))?;
                } else if method == "textDocument/publishDiagnostics" {
                    let params = &message["params"];
                    if params["uri"].as_str() == Some(&self.snapshot.uri)
                        && params["version"]
                            .as_i64()
                            .is_none_or(|v| v == i64::from(self.snapshot.version()))
                    {
                        let enabled = match self.provider {
                            Provider::Texlab => self.snapshot.settings.diagnostics,
                            Provider::Badness => self.snapshot.settings.lint,
                        };
                        if enabled {
                            let mut diagnostics = params["diagnostics"]
                                .as_array()
                                .map(|array| {
                                    array
                                        .iter()
                                        .filter_map(protocol::parse_diagnostic)
                                        .collect()
                                })
                                .unwrap_or_default();
                            if self.provider == Provider::Badness {
                                super::diagnostics::normalize_badness(
                                    &self.snapshot.source,
                                    &mut diagnostics,
                                );
                            } else if let Some(projection) = self.label_projection() {
                                projection.diagnostics(&mut diagnostics);
                            }
                            events.push(Event::Diagnostics {
                                snapshot: self.snapshot.identity(),
                                provider: self.provider,
                                diagnostics,
                            });
                        }
                    }
                }
                continue;
            }
            let Some(id) = message["id"].as_u64() else {
                continue;
            };
            if id == 1 {
                if let Some(error) = message.get("error") {
                    return Err(protocol::rpc_error_message(error));
                }
                protocol::validate_position_encoding(&message["result"]["capabilities"])?;
                self.phase.initialized(protocol::incremental_sync(
                    &message["result"]["capabilities"],
                ));
                self.notify("initialized", json!({}))?;
                self.notify(
                    "workspace/didChangeConfiguration",
                    json!({"settings":configuration(self.provider, &self.snapshot.settings)}),
                )?;
                events.extend(self.sync(&self.snapshot.clone())?);
                events.push(Event::Ready {
                    snapshot: self.snapshot.identity(),
                    provider: self.provider,
                });
            } else if let Some((request, _)) = self.pending.remove(&id) {
                if !request.matches(&self.snapshot) {
                    continue;
                }
                if let Some(error) = message.get("error") {
                    events.push(Event::RequestFailed {
                        request,
                        message: protocol::rpc_error_message(error),
                    });
                    continue;
                }
                let result = &message["result"];
                let event = match request.kind {
                    RequestKind::Format { .. } => {
                        protocol::parse_format_document_result(result.clone())
                            .map_err(|e| e.to_string())
                            .map(|edits| Event::Formatted {
                                request: request.clone(),
                                edits,
                            })
                    }
                    RequestKind::Completion { .. } => protocol::parse_completion_result(result)
                        .map(|(is_incomplete, mut items)| {
                            if let Some(projection) = self.label_projection() {
                                for item in &mut items {
                                    projection.completion(item);
                                }
                            }
                            Event::Completed {
                                request: request.clone(),
                                is_incomplete,
                                items,
                            }
                        }),
                    RequestKind::Hover { .. } => {
                        let mut contents = protocol::parse_hover_result(result).0;
                        if let Some(projection) = self.label_projection() {
                            projection.hover(&mut contents);
                        }
                        Ok(Event::Hovered {
                            request: request.clone(),
                            contents,
                        })
                    }
                };
                events.push(
                    event.unwrap_or_else(|message| Event::RequestFailed { request, message }),
                );
            }
        }
        let expired = self
            .pending
            .iter()
            .filter(|(_, (_, start))| start.elapsed() > TIMEOUT)
            .map(|(id, _)| *id)
            .collect::<Vec<_>>();
        for id in expired {
            let (request, _) = self.pending.remove(&id).unwrap();
            self.notify("$/cancelRequest", json!({"id":id}))?;
            events.push(Event::RequestFailed {
                request,
                message: format!("{} request timed out", self.provider.label()),
            });
        }
        if let Some(status) = self.child.try_wait().map_err(|e| e.to_string())? {
            return Err(format!("{} exited with {status}", self.provider.label()));
        }
        Ok(events)
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        // Closing queues breaks readers blocked on delivery. Killing the owned
        // process breaks pipe IO; bounded joins also cover hostile wrappers.
        self.outgoing.take();
        self.incoming.take();
        let _ = self.child.child_mut().kill();
        for reader in self.readers.drain(..) {
            let _ = crate::process::finish_reader_with_timeout(reader, Duration::from_millis(100));
        }
    }
}
fn formatting_params(
    provider: Provider,
    uri: &str,
    settings: &crate::tex::settings::TexSettings,
) -> Value {
    let mut params = protocol::format_document_params(uri);
    if provider == Provider::Badness
        && let Some(indent) = settings
            .badness_configuration
            .get("indentWidth")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
    {
        // Badness uses the request's indentation over its JSON fallback. Keep
        // them in agreement; discovered TOML remains authoritative upstream.
        params["options"]["tabSize"] = json!(indent);
    }
    params
}

fn configuration(provider: Provider, settings: &crate::tex::settings::TexSettings) -> Value {
    match provider {
        Provider::Texlab => settings.texlab_configuration.clone(),
        Provider::Badness => settings.badness_configuration.clone(),
    }
}
fn configuration_response(
    provider: Provider,
    settings: &crate::tex::settings::TexSettings,
    params: &Value,
) -> Value {
    let settings = configuration(provider, settings);
    let items = params["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|item| {
                    let Some(section) = item["section"].as_str().filter(|s| !s.is_empty()) else {
                        return settings.clone();
                    };
                    section
                        .split('.')
                        .fold(&settings, |value, part| &value[part])
                        .clone()
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    json!(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn snapshot(root: &std::path::Path, source: &str) -> Snapshot {
        use tiptoptyp_core::document::{DocumentKey, WindowSessionId};
        let settings = crate::tex::settings::TexSettings::default();
        let mut snapshot = Snapshot {
            generation: crate::lsp::Generation(1),
            key: DocumentKey::new(WindowSessionId::new(1), 2, 0),
            uri: url::Url::from_file_path(root.join("main.tex"))
                .unwrap()
                .into(),
            source: std::sync::Arc::from(source),
            root: root.into(),
            tools: crate::tex::tools::TexTools::resolve(&settings),
            settings,
        };
        // Protocol cases below own their mailboxes. The Session still owns a
        // real process for health/Drop checks, but it never supplies test data.
        snapshot.tools.texlab.program = "/bin/sleep".into();
        snapshot.tools.texlab.origin = crate::toolchain::ToolOrigin::Custom;
        snapshot.tools.texlab.command.arguments = "30".into();
        snapshot
    }

    #[cfg(unix)]
    fn memory_session(
        snapshot: &Snapshot,
    ) -> (Session, SyncSender<Result<Value, String>>, Receiver<Value>) {
        let mut session = Session::start(Provider::Texlab, snapshot).unwrap();
        let (outgoing, sent) = mpsc::sync_channel(PIPE_LIMIT);
        let (messages, incoming) = mpsc::sync_channel(PIPE_LIMIT);
        // Admission happens synchronously before assertions, independently of
        // kernel pipes, reader scheduling, shell startup or framing fixtures.
        session.outgoing = Some(outgoing);
        session.incoming = Some(incoming);
        (session, messages, sent)
    }

    #[cfg(unix)]
    #[test]
    fn framed_stdio_initialization_reaches_ready() {
        use std::io::Read as _;
        let directory = tempfile::tempdir().unwrap();
        let capture = directory.path().join("initialize.json");
        let mut snapshot = snapshot(directory.path(), "A short document.");
        let response = json!({"jsonrpc":"2.0","id":1,
            "result":{"capabilities":{"positionEncoding":"utf-16"}}});
        let payload = serde_json::to_string(&response).unwrap();
        let script = format!(
            concat!(
                "cr=$(printf '\\r'); length=; ",
                "while IFS= read -r line; do ",
                "case \"$line\" in ",
                "'Content-Length: '*) length=${{line#'Content-Length: '}}; length=${{length%\"$cr\"}};; ",
                "\"$cr\") break;; esac; done; ",
                "/bin/dd bs=1 count=\"$length\" of=\"$TTT_TEST_INITIALIZE_CAPTURE\" 2>/dev/null || exit 1; ",
                "printf '%s\\r\\n\\r\\n%s' 'Content-Length: {}' '{}'; ",
                "exec /bin/sleep 30"
            ),
            payload.len(),
            payload,
        );
        snapshot.tools.texlab.program = "/bin/sh".into();
        snapshot.tools.texlab.command.arguments = shlex::try_join(["-c", script.as_str()]).unwrap();
        snapshot.tools.texlab.command.environment =
            json!({"TTT_TEST_INITIALIZE_CAPTURE":capture}).to_string();
        let mut session = Session::start(Provider::Texlab, &snapshot).unwrap();
        // Only this transport witness waits for a child. Protocol case matrices
        // below do not depend on process/reader startup at all.
        let received = session
            .incoming
            .as_ref()
            .unwrap()
            .recv_timeout(Duration::from_secs(10));
        let message = match received {
            Ok(Ok(message)) => message,
            result => {
                let status = session.child.try_wait();
                let mut stderr = String::new();
                if let Ok(log) = File::open(&session.log) {
                    let _ = log.take(4096).read_to_string(&mut stderr);
                }
                panic!(
                    "TeX stdio fixture did not initialize: {result:?}; child={status:?}; stderr={stderr:?}"
                );
            }
        };
        assert_eq!(message, response);
        let request: Value = serde_json::from_slice(&fs::read(capture).unwrap()).unwrap();
        assert_eq!(request["method"], "initialize");
        assert_eq!(request["id"], 1);
        assert_eq!(
            request["params"]["capabilities"]["general"]["positionEncodings"],
            json!(["utf-16"])
        );
        let (queued, incoming) = mpsc::sync_channel(PIPE_LIMIT);
        queued.send(Ok(message)).unwrap();
        session.incoming = Some(incoming);
        let events = session.poll().unwrap();
        assert!(events.iter().any(|event| {
            matches!(event, Event::Ready { snapshot: ready, .. } if *ready == snapshot.identity())
        }));
        assert_eq!(
            session.phase.opened().unwrap().identity,
            snapshot.identity()
        );
    }

    #[test]
    fn initialization_keeps_open_source_and_sync_mode_in_the_ready_phase() {
        let mut phase = SessionPhase::Initializing {
            started: Instant::now(),
        };
        assert!(!phase.is_ready());
        assert!(phase.opened().is_none());
        assert!(phase.change("α").range.is_none());
        phase.initialized(true);
        let identity = super::super::Identity {
            generation: crate::lsp::Generation(1),
            key: tiptoptyp_core::document::DocumentKey::new(
                tiptoptyp_core::document::WindowSessionId::new(1),
                2,
                3,
            ),
            uri: "file:///paper.tex".into(),
        };
        if let SessionPhase::Ready { document, .. } = &mut phase {
            *document = Some(OpenDocument {
                projection: None,
                identity: identity.clone(),
                source: std::sync::Arc::from("α before"),
            });
        }
        assert!(phase.change("α after").range.is_some());
        phase.initialized(false);
        assert_eq!(phase.opened().unwrap().identity, identity);
        assert!(phase.change("α after").range.is_none());
        phase.close_document();
        assert!(phase.opened().is_none());
        assert!(phase.is_ready());
    }

    #[cfg(unix)]
    #[test]
    fn negotiated_incremental_changes_use_the_last_sent_source_and_keep_the_session() {
        use std::sync::Arc;
        use tiptoptyp_core::text::{LspTextEdit, ScalarOffset, apply_text_edits};
        let directory = tempfile::tempdir().unwrap();
        for incremental in [false, true] {
            let mut snapshot = snapshot(directory.path(), "文😀 old");
            let (mut session, queued, sent) = memory_session(&snapshot);
            queued
                .send(Ok(json!({"jsonrpc":"2.0","id":1,"result":{"capabilities":{"textDocumentSync":{"change":if incremental { 2 } else { 1 }}}}})))
                .unwrap();
            session.poll().unwrap();
            let startup: Vec<_> = sent.try_iter().collect();
            assert_eq!(
                startup
                    .iter()
                    .filter(|message| message["method"] == "textDocument/didOpen")
                    .count(),
                1
            );
            for source in ["文😀 new", "文😀 next"] {
                let previous = snapshot.source.clone();
                snapshot.key = snapshot.key.after_edit();
                snapshot.source = Arc::from(source);
                session.sync(&snapshot).unwrap();
                let messages: Vec<_> = sent.try_iter().collect();
                assert_eq!(messages.len(), 1);
                assert_eq!(messages[0]["method"], "textDocument/didChange");
                let change = &messages[0]["params"]["contentChanges"][0];
                assert_eq!(change.get("range").is_some(), incremental);
                if incremental {
                    let edit = LspTextEdit {
                        range: serde_json::from_value(change["range"].clone()).unwrap(),
                        new_text: change["text"].as_str().unwrap().into(),
                    };
                    assert_eq!(
                        apply_text_edits(&previous, &[edit], [ScalarOffset::new(0); 2])
                            .unwrap()
                            .text,
                        source
                    );
                    assert!(change["text"].as_str().unwrap().len() < source.len());
                } else {
                    assert_eq!(change["text"], source);
                }
            }
            assert!(session.phase.is_ready());
            assert_eq!(session.phase.opened().unwrap().identity.key.epoch, 2);
        }
    }

    #[cfg(unix)]
    #[test]
    fn queued_unversioned_publication_keeps_its_original_snapshot_after_sync() {
        exercise_queued_publications(true, false);
    }

    #[cfg(unix)]
    #[test]
    fn queued_initialization_readies_new_document_without_relabeling_old_diagnostics() {
        exercise_queued_publications(false, true);
    }

    #[cfg(unix)]
    fn exercise_queued_publications(initialized_before_sync: bool, switch_document: bool) {
        use std::sync::Arc;
        use tiptoptyp_core::document::DocumentKey;
        let directory = tempfile::tempdir().unwrap();
        let diagnostic_capacity = PIPE_LIMIT - usize::from(!initialized_before_sync);
        for (clear, queued_count) in [
            (false, 1),
            (true, 1),
            (false, diagnostic_capacity),
            (true, diagnostic_capacity),
        ] {
            let mut snapshot = snapshot(directory.path(), "old");
            let (mut session, queued, _sent) = memory_session(&snapshot);
            let diagnostics = if clear {
                json!([])
            } else {
                json!([{
                    "range":{"start":{"line":0,"character":0},"end":{"line":0,"character":3}},
                    "message":"old source warning","severity":2
                }])
            };
            queued
                .send(Ok(json!({"jsonrpc":"2.0","id":1,
                    "result":{"capabilities":{"positionEncoding":"utf-16"}}})))
                .unwrap();
            if initialized_before_sync {
                assert!(
                    session
                        .poll()
                        .unwrap()
                        .iter()
                        .any(|event| matches!(event, Event::Ready { .. }))
                );
            }
            for _ in 0..queued_count {
                queued
                    .send(Ok(
                        json!({"jsonrpc":"2.0", "method":"textDocument/publishDiagnostics",
                        "params":{"uri":snapshot.uri,"diagnostics":diagnostics}}),
                    ))
                    .unwrap();
            }
            let old = snapshot.identity();
            if switch_document {
                snapshot.key = DocumentKey::new(snapshot.key.owner, snapshot.key.epoch + 1, 0);
                snapshot.uri = url::Url::from_file_path(directory.path().join("new-document.tex"))
                    .unwrap()
                    .into();
            } else {
                snapshot.key = snapshot.key.after_edit();
            }
            snapshot.source = Arc::from("newer");
            let mut events = session.sync(&snapshot).unwrap();
            events.extend(session.poll().unwrap());
            let ready: Vec<_> = events
                .iter()
                .filter_map(|event| match event {
                    Event::Ready { snapshot, .. } => Some(snapshot.clone()),
                    _ => None,
                })
                .collect();
            let publications: Vec<_> = events
                .into_iter()
                .filter_map(|event| match event {
                    Event::Diagnostics {
                        snapshot,
                        diagnostics,
                        ..
                    } => Some((snapshot, diagnostics)),
                    _ => None,
                })
                .collect();
            assert_eq!(
                publications.len(),
                queued_count,
                "every queued publication must remain available, including a full mailbox"
            );
            for (identity, diagnostics) in publications {
                assert_eq!(diagnostics.len(), usize::from(!clear));
                assert_eq!(
                    identity, old,
                    "old diagnostics, including empty clears, cannot become a fresh revision"
                );
            }
            assert_eq!(
                ready,
                if initialized_before_sync {
                    Vec::new()
                } else {
                    vec![snapshot.identity()]
                },
                "the initialized session must become usable for the new document, including a tab/URI switch"
            );
        }
    }
    #[test]
    fn badness_format_request_honors_configured_indentation() {
        let mut settings = crate::tex::settings::TexSettings::default();
        let uri = "file:///workspace/main.tex";
        for indent in [0, 2, 4, 8] {
            settings.badness_configuration["indentWidth"] = json!(indent);
            let params = formatting_params(Provider::Badness, uri, &settings);
            assert_eq!(params["options"]["tabSize"], indent);
            assert_eq!(params["textDocument"]["uri"], uri);
            assert_eq!(params["options"]["insertSpaces"], true);
            assert_eq!(
                formatting_params(Provider::Texlab, uri, &settings)["options"]["tabSize"],
                2
            );
        }
    }

    #[test]
    fn user_configuration_overrides_reach_whole_and_section_requests() {
        let settings = crate::tex::settings::TexSettings {
            texlab_configuration: json!({"texlab":{"build":{"onSave":true}}}),
            badness_configuration: json!({"lineWidth":100,"indentWidth":4}),
            ..Default::default()
        };
        assert_eq!(
            configuration(Provider::Texlab, &settings),
            settings.texlab_configuration
        );
        assert_eq!(
            configuration_response(
                Provider::Texlab,
                &settings,
                &json!({"items":[{"section":"texlab.build.onSave"},{"section":"missing"}]})
            ),
            json!([true, null])
        );
        assert_eq!(
            configuration_response(Provider::Badness, &settings, &json!({"items":[{}]})),
            json!([settings.badness_configuration])
        );
    }

    #[test]
    fn texlab_cannot_duplicate_build_lint_or_format_roles() {
        let config = configuration(
            Provider::Texlab,
            &crate::tex::settings::TexSettings::default(),
        );
        assert_eq!(config["texlab"]["build"]["onSave"], false);
        assert_eq!(config["texlab"]["chktex"]["onEdit"], false);
        assert_eq!(config["texlab"]["latexFormatter"], "none");
        assert_eq!(
            configuration_response(
                Provider::Texlab,
                &crate::tex::settings::TexSettings::default(),
                &json!({"items":[{"section":"texlab"},{"section":"texlab.build.onSave"}]})
            )[1],
            false
        );
    }
}
