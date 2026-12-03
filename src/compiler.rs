//! Shared build service. Engine adapters own processes and translate output;
//! this owner schedules requests and publishes canonical PDF artifacts.
mod markdown;
mod tex;
mod typst;

use crate::{
    diagnostics::DiagnosticReport,
    language_support::BuildEngineKind,
    worker::{LatestReceiver, LatestSender, latest_channel},
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::Duration,
};
use tiptoptyp_core::document::TypesettingLanguage;

const WORKER_POLL_INTERVAL: Duration = Duration::from_millis(15);
pub(crate) use markdown::DEFAULT_PREAMBLE as DEFAULT_MARKDOWN_PREAMBLE;
pub(crate) use tex::TexOptions;
pub(crate) use tex::magic::MagicContext as TexMagicContext;
pub(crate) use typst::TypstOptions;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EngineConfig {
    Typst(TypstOptions),
    Tex(TexOptions),
    Markdown {
        typst: TypstOptions,
        preamble: Arc<str>,
    },
}
impl EngineConfig {
    pub(crate) fn kind(&self) -> BuildEngineKind {
        match self {
            Self::Typst(_) => BuildEngineKind::Typst,
            Self::Tex(_) => BuildEngineKind::Tex,
            Self::Markdown { .. } => BuildEngineKind::Markdown,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct CompileInput {
    pub(crate) language: TypesettingLanguage,
    pub(crate) source: Arc<str>,
    pub(crate) source_dir: PathBuf,
    pub(crate) project_root: PathBuf,
    pub(crate) display_name: String,
}

#[derive(Debug, Clone)]
pub(crate) struct CompileRequest {
    pub(crate) revision: u64,
    pub(crate) input: CompileInput,
    pub(crate) engine: EngineConfig,
}
impl CompileRequest {
    fn validate(&self) -> Result<(), String> {
        if self.input.language == self.engine.kind().language() {
            Ok(())
        } else {
            Err(format!(
                "The {:?} engine cannot compile {:?} source",
                self.engine.kind(),
                self.input.language
            ))
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct CompileArtifact {
    pub(crate) key: ArtifactKey,
    pub(crate) pdf: Arc<[u8]>,
    pub(crate) diagnostics: DiagnosticReport,
    pub(crate) synctex: Option<Arc<crate::synctex::Artifact>>,
    pub(crate) tex_labels: Option<Arc<crate::tex::labels::CompiledLabels>>,
}

pub(crate) use tiptoptyp_core::preview::ArtifactKey;

#[derive(Debug)]
pub(crate) enum CompileEvent {
    TexResolved(TexBuildInfo),
    Started,
    Failed(DiagnosticReport),
    Artifact(CompileArtifact),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TexBuildInfo {
    pub(crate) entry: PathBuf,
    pub(crate) engine: crate::tex::settings::BuildEngine,
}

#[derive(Debug)]
pub(crate) struct CompileResult {
    request_generation: u64,
    pub(crate) revision: u64,
    pub(crate) elapsed: Duration,
    pub(crate) event: CompileEvent,
}

enum CompilerCommand {
    Request(u64, CompileRequest, Option<Weak<TexCompileDocument>>),
    Pause,
    CollectClosedTex,
}

/// Held by the open tab. Worker-side references are weak so closing a tab
/// still retires its cached resources when the preview is otherwise idle.
pub(crate) struct TexCompileDocument {
    requests: Weak<LatestSender<CompilerCommand>>,
}

impl Drop for TexCompileDocument {
    fn drop(&mut self) {
        if let Some(requests) = self.requests.upgrade() {
            let _ = requests.send_if_empty(CompilerCommand::CollectClosedTex);
        }
    }
}

pub(crate) struct Compiler {
    requests: Option<Arc<LatestSender<CompilerCommand>>>,
    results: Receiver<CompileResult>,
    disconnected: AtomicBool,
    worker: Option<thread::JoinHandle<()>>,
    latest_revision: Arc<AtomicU64>,
    latest_request: Arc<AtomicU64>,
}

impl Compiler {
    pub(crate) fn is_latest(&self, result: &CompileResult) -> bool {
        result.request_generation == self.latest_request.load(Ordering::Acquire)
    }

    pub(crate) fn new(context: crate::worker::RepaintTarget) -> Self {
        let (request_tx, request_rx) = latest_channel::<CompilerCommand>();
        let (result_tx, result_rx) = mpsc::channel::<CompileResult>();
        let latest_revision = Arc::new(AtomicU64::new(0));
        let latest_request = Arc::new(AtomicU64::new(0));
        let worker_latest_request = latest_request.clone();

        let worker = thread::Builder::new()
            .name("tiptoptyp-compiler".to_owned())
            .spawn(move || worker_loop(request_rx, result_tx, context, worker_latest_request))
            .ok();

        Self {
            requests: worker.as_ref().map(|_| Arc::new(request_tx)),
            results: result_rx,
            disconnected: AtomicBool::new(false),
            worker,
            latest_revision,
            latest_request,
        }
    }

    pub(crate) fn request(&self, request: CompileRequest) -> Result<(), String> {
        self.request_with_document(request, None)
    }

    pub(crate) fn track_tex_document(&self) -> Arc<TexCompileDocument> {
        Arc::new(TexCompileDocument {
            requests: self
                .requests
                .as_ref()
                .map(Arc::downgrade)
                .unwrap_or_default(),
        })
    }

    pub(crate) fn request_with_document(
        &self,
        request: CompileRequest,
        document: Option<&Arc<TexCompileDocument>>,
    ) -> Result<(), String> {
        let generation = self
            .latest_request
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        self.latest_revision
            .store(request.revision, Ordering::Release);
        self.requests
            .as_ref()
            .ok_or_else(|| "The preview worker has stopped".to_owned())?
            .send(CompilerCommand::Request(
                generation,
                request,
                document.map(Arc::downgrade),
            ))
            .map_err(|_| "The preview worker stopped unexpectedly".to_owned())
    }

    pub(crate) fn pause(&self, revision: u64) -> Result<(), String> {
        self.latest_request.fetch_add(1, Ordering::AcqRel);
        // Interrupt PDF inspection before asking the worker to retire its backend.
        self.latest_revision
            .store(revision.wrapping_add(1), Ordering::Release);
        self.requests
            .as_ref()
            .ok_or_else(|| "The preview worker has stopped".to_owned())?
            .send(CompilerCommand::Pause)
            .map_err(|_| "The preview worker stopped unexpectedly".to_owned())
    }

    pub(crate) fn try_recv(&self) -> Option<CompileResult> {
        loop {
            let event = crate::worker::poll_service(&self.results, &self.disconnected)?;
            match event {
                Ok(result)
                    if result.request_generation == self.latest_request.load(Ordering::Acquire) =>
                {
                    return Some(result);
                }
                Ok(_) => continue,
                Err(()) => {
                    return Some(CompileResult {
                        request_generation: self.latest_request.load(Ordering::Acquire),
                        revision: self.latest_revision.load(Ordering::Acquire),
                        elapsed: Duration::ZERO,
                        event: CompileEvent::Failed(DiagnosticReport::error(
                            "The preview worker stopped unexpectedly".into(),
                        )),
                    });
                }
            }
        }
    }
}

impl Drop for Compiler {
    fn drop(&mut self) {
        // Closing the only request sender wakes the worker. Joining guarantees
        // the backend drops and reaps its process before the app exits.
        self.requests.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Internal adapter output; no compiler log syntax crosses this boundary.
struct EngineResult {
    revision: u64,
    elapsed: Duration,
    event: EngineEvent,
}
enum EngineEvent {
    TexResolved(TexBuildInfo),
    Started,
    Failed(DiagnosticReport),
    Pdf {
        pdf: Arc<[u8]>,
        diagnostics: DiagnosticReport,
        synctex: Option<Arc<crate::synctex::Artifact>>,
        tex_labels: Option<Arc<crate::tex::labels::CompiledLabels>>,
    },
}

enum Backend {
    Typst(Box<typst::Backend>),
    Tex {
        compiler: Box<tex::Backend>,
        document: Option<Weak<TexCompileDocument>>,
    },
}
impl Backend {
    fn matches(&self, config: &EngineConfig, owner: Option<&Weak<TexCompileDocument>>) -> bool {
        match (self, config) {
            (Self::Typst(_), EngineConfig::Typst(_) | EngineConfig::Markdown { .. }) => true,
            (Self::Tex { document, .. }, EngineConfig::Tex(_)) => {
                match (document.as_ref(), owner) {
                    (None, None) => true,
                    (Some(current), Some(next)) => current.ptr_eq(next),
                    _ => false,
                }
            }
            _ => false,
        }
    }
    fn submit(&mut self, request: &CompileRequest) -> Result<(), String> {
        match (self, &request.engine) {
            (
                Self::Typst(backend),
                EngineConfig::Typst(options) | EngineConfig::Markdown { typst: options, .. },
            ) => backend.submit(request, options),
            (Self::Tex { compiler, .. }, EngineConfig::Tex(options)) => {
                compiler.submit(request, options)
            }
            _ => Err("Build engine configuration changed".into()),
        }
    }
    fn poll(&mut self, current: impl Fn() -> bool) -> Vec<EngineResult> {
        if !current() {
            return Vec::new();
        }
        match self {
            Self::Typst(backend) => backend.poll(),
            Self::Tex { compiler, document } => compiler.poll(|| {
                current()
                    && document
                        .as_ref()
                        .is_none_or(|owner| owner.strong_count() > 0)
            }),
        }
    }
    fn is_running(&self) -> bool {
        match self {
            Self::Typst(backend) => backend.is_running(),
            Self::Tex { compiler, .. } => compiler.is_running(),
        }
    }
}

#[derive(Default)]
struct Backends {
    active: Option<Backend>,
    parked_tex: Vec<(Weak<TexCompileDocument>, Box<tex::Backend>)>,
}

impl Backends {
    fn poll_parked_preambles(&mut self) {
        for (owner, compiler) in &mut self.parked_tex {
            if owner.strong_count() > 0 && compiler.is_preparing_preamble() {
                compiler.poll_preamble();
            }
        }
    }

    fn has_work(&self) -> bool {
        self.active.as_ref().is_some_and(Backend::is_running)
            || self.parked_tex.iter().any(|(owner, compiler)| {
                owner.strong_count() > 0 && compiler.is_preparing_preamble()
            })
    }

    fn retire_active(&mut self) {
        if let Some(Backend::Tex {
            mut compiler,
            document: Some(document),
        }) = self.active.take()
        {
            compiler.cancel();
            if document.strong_count() > 0 && compiler.has_retained_state() {
                self.parked_tex.push((document, compiler));
            }
        }
    }

    fn collect_closed_tex(&mut self) {
        if let Some(Backend::Tex {
            document: Some(document),
            ..
        }) = &self.active
            && document.strong_count() == 0
        {
            self.active = None;
        }
        self.parked_tex
            .retain(|(document, _)| document.strong_count() > 0);
    }

    fn submit(
        &mut self,
        request: &CompileRequest,
        document: Option<Weak<TexCompileDocument>>,
    ) -> Result<(), String> {
        if self
            .active
            .as_ref()
            .is_some_and(|backend| !backend.matches(&request.engine, document.as_ref()))
        {
            self.retire_active();
        }
        self.active
            .get_or_insert_with(|| match &request.engine {
                EngineConfig::Typst(_) | EngineConfig::Markdown { .. } => {
                    Backend::Typst(Box::new(typst::Backend::new()))
                }
                EngineConfig::Tex(_) => {
                    let parked = document.as_ref().and_then(|document| {
                        self.parked_tex
                            .iter()
                            .position(|(owner, _)| owner.ptr_eq(document))
                    });
                    Backend::Tex {
                        compiler: parked
                            .map(|index| self.parked_tex.swap_remove(index).1)
                            .unwrap_or_else(|| Box::new(tex::Backend::new())),
                        document,
                    }
                }
            })
            .submit(request)
    }
}

struct ResultSender {
    sender: Sender<CompileResult>,
    generation: u64,
    latest: Arc<AtomicU64>,
}
impl ResultSender {
    fn is_current(&self) -> bool {
        self.generation == self.latest.load(Ordering::Acquire)
    }
    fn send(&self, mut result: CompileResult) -> bool {
        result.request_generation = self.generation;
        self.sender.send(result).is_ok()
    }
}
#[cfg(test)]
impl From<Sender<CompileResult>> for ResultSender {
    fn from(sender: Sender<CompileResult>) -> Self {
        Self {
            sender,
            generation: 0,
            latest: Arc::new(AtomicU64::new(0)),
        }
    }
}

fn worker_loop(
    requests: LatestReceiver<CompilerCommand>,
    results: Sender<CompileResult>,
    context: crate::worker::RepaintTarget,
    latest_request: Arc<AtomicU64>,
) {
    let mut results = ResultSender {
        sender: results,
        generation: 0,
        latest: latest_request,
    };
    let mut next_artifact_generation = 1_u64;
    let mut backends = Backends::default();
    loop {
        backends.poll_parked_preambles();
        if let Some(backend) = &mut backends.active {
            for result in backend.poll(|| results.is_current()) {
                publish_engine_result(result, &results, &context, &mut next_artifact_generation);
            }
        }
        // Paused/idle workers sleep on the queue; only live processes need polling.
        let command = if backends.has_work() {
            requests.recv_timeout(WORKER_POLL_INTERVAL)
        } else {
            requests.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        if command.is_ok() {
            backends.collect_closed_tex();
        }
        match command {
            Ok(CompilerCommand::CollectClosedTex) => {}
            Ok(CompilerCommand::Pause) => backends.retire_active(),
            Ok(CompilerCommand::Request(generation, request, document)) => {
                if generation != results.latest.load(Ordering::Acquire) {
                    continue;
                }
                if document
                    .as_ref()
                    .is_some_and(|owner| owner.strong_count() == 0)
                {
                    backends.retire_active();
                    continue;
                }
                results.generation = generation;
                let submitted = request
                    .validate()
                    .and_then(|()| backends.submit(&request, document));
                if let Err(error) = submitted {
                    // No old process may continue publishing after a rejected build.
                    backends.retire_active();
                    send_result(
                        &results,
                        &context,
                        CompileResult {
                            request_generation: 0,
                            revision: request.revision,
                            elapsed: Duration::ZERO,
                            event: CompileEvent::Failed(DiagnosticReport::error(error)),
                        },
                    );
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn publish_engine_result(
    result: EngineResult,
    results: &ResultSender,
    context: &crate::worker::RepaintTarget,
    next_artifact_generation: &mut u64,
) {
    if !results.is_current() {
        return;
    }
    let event = match result.event {
        EngineEvent::TexResolved(info) => CompileEvent::TexResolved(info),
        EngineEvent::Started => CompileEvent::Started,
        EngineEvent::Failed(report) => CompileEvent::Failed(report),
        EngineEvent::Pdf {
            pdf,
            diagnostics,
            synctex,
            tex_labels,
        } => {
            let key = ArtifactKey {
                revision: result.revision,
                generation: *next_artifact_generation,
            };
            *next_artifact_generation = (*next_artifact_generation).wrapping_add(1).max(1);
            publish_compiled_artifact(
                CompileArtifact {
                    key,
                    pdf,
                    diagnostics,
                    synctex,
                    tex_labels,
                },
                result.elapsed,
                results,
                context,
            );
            return;
        }
    };
    send_result(
        results,
        context,
        CompileResult {
            request_generation: 0,
            revision: result.revision,
            elapsed: result.elapsed,
            event,
        },
    );
}

fn publish_compiled_artifact(
    artifact: CompileArtifact,
    elapsed: Duration,
    results: &ResultSender,
    context: &crate::worker::RepaintTarget,
) {
    // Publish canonical compiler bytes once; PDFium owns all viewer parsing.
    send_result(
        results,
        context,
        CompileResult {
            request_generation: 0,
            revision: artifact.key.revision,
            elapsed,
            event: CompileEvent::Artifact(artifact),
        },
    );
}

fn send_result(
    results: &ResultSender,
    context: &crate::worker::RepaintTarget,
    result: CompileResult,
) {
    if results.send(result) {
        context.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ArtifactKey, CompileEvent, CompileInput, CompileRequest, CompileResult, Compiler,
        CompilerCommand, EngineConfig, TypstOptions, worker_loop,
    };
    use crate::{diagnostics::DiagnosticReport, worker::latest_channel};
    use std::{
        fs,
        path::PathBuf,
        sync::{Arc, atomic::AtomicU64, mpsc},
        time::{Duration, Instant},
    };
    use tiptoptyp_core::document::TypesettingLanguage;

    #[test]
    fn same_revision_requests_never_admit_a_previous_engine_or_root_artifact() {
        let mut compiler = Compiler::new(crate::worker::RepaintTarget::test());
        let (sender, receiver) = mpsc::channel();
        compiler.results = receiver;
        compiler
            .latest_request
            .store(2, std::sync::atomic::Ordering::Release);
        for request_generation in [1, 2] {
            sender
                .send(CompileResult {
                    request_generation,
                    revision: 7,
                    elapsed: Duration::ZERO,
                    event: CompileEvent::Started,
                })
                .unwrap();
        }
        assert_eq!(compiler.try_recv().unwrap().request_generation, 2);
        assert!(compiler.try_recv().is_none());
        compiler.pause(7).unwrap();
        sender
            .send(CompileResult {
                request_generation: 2,
                revision: 7,
                elapsed: Duration::ZERO,
                event: CompileEvent::Started,
            })
            .unwrap();
        assert!(compiler.try_recv().is_none());
    }

    #[test]
    fn mismatched_engine_is_rejected_before_touching_the_project_or_executable() {
        let project = tempfile::tempdir().unwrap();
        let (tx, rx) = latest_channel();
        let (results, received) = mpsc::channel();
        tx.send(CompilerCommand::Request(
            0,
            CompileRequest {
                revision: 19,
                input: CompileInput {
                    language: TypesettingLanguage::Tex,
                    source: "\\documentclass{article}".into(),
                    source_dir: project.path().join("missing"),
                    project_root: project.path().to_owned(),
                    display_name: "paper.tex".to_owned(),
                },
                engine: EngineConfig::Typst(TypstOptions {
                    command: crate::tool_command::CommandCustomization::for_tool(
                        crate::toolchain::ToolKind::Typst,
                    )
                    .into(),
                    executable: "must-not-run".into(),
                    font_paths: Vec::new(),
                }),
            },
            None,
        ))
        .unwrap();
        drop(tx);
        worker_loop(
            rx,
            results,
            crate::worker::RepaintTarget::test(),
            Arc::new(AtomicU64::new(0)),
        );
        let result = received.recv().unwrap();
        assert_eq!(result.revision, 19);
        let CompileEvent::Failed(report) = result.event else {
            panic!("expected mismatch failure")
        };
        assert_eq!(report.raw, "The Typst engine cannot compile Tex source");
        assert_eq!(
            report.diagnostics[0].source,
            crate::diagnostics::DiagnosticSource::Global
        );
        assert!(received.try_recv().is_err());
        assert_eq!(fs::read_dir(project.path()).unwrap().count(), 0);
    }

    #[test]
    fn engine_pdf_events_share_exact_bytes_and_get_distinct_generations_without_inspection() {
        use super::{EngineEvent, EngineResult, publish_engine_result};
        let (tx, rx) = mpsc::channel();
        let pdf: Arc<[u8]> = Arc::from(b"%PDF-engine-output\0".as_slice());
        let mut generation = 12;
        for _ in 0..2 {
            publish_engine_result(
                EngineResult {
                    revision: 7,
                    elapsed: Duration::from_millis(4),
                    event: EngineEvent::Pdf {
                        synctex: None,
                        tex_labels: None,
                        pdf: pdf.clone(),
                        diagnostics: DiagnosticReport::default(),
                    },
                },
                &super::ResultSender::from(tx.clone()),
                &crate::worker::RepaintTarget::test(),
                &mut generation,
            );
        }
        let results: Vec<_> = rx.try_iter().collect();
        assert_eq!(
            results.len(),
            2,
            "PDF export must not invoke optional metadata tools"
        );
        for (result, expected) in results.iter().zip([12, 13]) {
            let CompileEvent::Artifact(artifact) = &result.event else {
                panic!("expected canonical artifact")
            };
            assert!(
                Arc::ptr_eq(&pdf, &artifact.pdf),
                "publication must not copy or reconstruct the PDF"
            );
            assert_eq!(
                artifact.key,
                ArtifactKey {
                    revision: 7,
                    generation: expected
                }
            );
        }
        assert_eq!(generation, 14);
    }

    #[test]
    fn an_idle_compiler_can_be_paused_and_reaped_cleanly() {
        let compiler = Compiler::new(crate::worker::RepaintTarget::test());
        compiler.pause(7).expect("pause compiler worker");
        drop(compiler);
    }

    #[test]
    fn queued_compiler_commands_apply_only_the_last_request_or_pause() {
        let project = tempfile::tempdir().unwrap();
        for commands in [
            vec![Some(1), Some(2)],
            vec![Some(1), None],
            vec![None, Some(2)],
            vec![Some(1), None, Some(2)],
            vec![None, Some(1), None],
        ] {
            let expected_revision = *commands.last().unwrap();
            let (request_tx, request_rx) = latest_channel();
            let (result_tx, result_rx) = mpsc::channel();
            for revision in commands {
                let command = revision.map_or(CompilerCommand::Pause, |revision| {
                    CompilerCommand::Request(
                        0,
                        CompileRequest {
                            revision,
                            input: CompileInput {
                                language: TypesettingLanguage::Typst,

                                source: "".into(),
                                // Resolve fails deterministically before starting a process.
                                source_dir: project.path().join("missing"),
                                project_root: project.path().to_path_buf(),
                                display_name: "main.typ".to_owned(),
                            },

                            engine: EngineConfig::Typst(TypstOptions {
                                command: crate::tool_command::CommandCustomization::for_tool(
                                    crate::toolchain::ToolKind::Typst,
                                )
                                .into(),
                                executable: PathBuf::from("unused-typst"),
                                font_paths: Vec::new(),
                            }),
                        },
                        None,
                    )
                });
                request_tx.send(command).unwrap();
            }
            // Closing a parked tab must not replace a queued build or pause.
            request_tx
                .send_if_empty(CompilerCommand::CollectClosedTex)
                .unwrap();
            drop(request_tx);
            worker_loop(
                request_rx,
                result_tx,
                crate::worker::RepaintTarget::test(),
                Arc::new(AtomicU64::new(0)),
            );
            let results = result_rx.try_iter().collect::<Vec<_>>();
            assert_eq!(results.len(), usize::from(expected_revision.is_some()));
            if let Some(revision) = expected_revision {
                assert_eq!(results[0].revision, revision);
                assert!(matches!(results[0].event, CompileEvent::Failed(_)));
            }
        }
    }

    #[test]
    fn closing_a_tex_document_wakes_an_idle_compiler_to_release_its_cache() {
        let (sender, receiver) = latest_channel();
        let sender = Arc::new(sender);
        let tab = Arc::new(super::TexCompileDocument {
            requests: Arc::downgrade(&sender),
        });
        let owner = Arc::downgrade(&tab);
        assert!(receiver.try_recv().is_err());
        drop(tab);
        assert_eq!(owner.strong_count(), 0);
        assert!(matches!(
            receiver.try_recv(),
            Ok(CompilerCommand::CollectClosedTex)
        ));
    }

    #[test]
    #[ignore = "requires typst and real filesystem notifications"]
    fn persistent_watcher_compiles_errors_and_recovers() {
        let root = tempfile::tempdir().unwrap();
        let compiler = Compiler::new(crate::worker::RepaintTarget::test());
        let typst_executable = std::env::var_os("TIPTOPTYP_TEST_TYPST")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("typst"));
        let request = |revision, source: &str| CompileRequest {
            revision,
            input: CompileInput {
                language: TypesettingLanguage::Typst,

                source: source.into(),
                source_dir: root.path().to_path_buf(),
                project_root: root.path().to_path_buf(),
                display_name: "integration.typ".to_owned(),
            },

            engine: EngineConfig::Typst(TypstOptions {
                command: crate::tool_command::CommandCustomization::for_tool(
                    crate::toolchain::ToolKind::Typst,
                )
                .into(),
                executable: typst_executable.clone(),
                font_paths: Vec::new(),
            }),
        };

        compiler.request(request(1, "= First build")).unwrap();
        let first_artifact = wait_for_revision(&compiler, 1, |event| {
            matches!(event, CompileEvent::Artifact(_))
        });
        assert!(matches!(
            first_artifact.event,
            CompileEvent::Artifact(artifact) if artifact.pdf.starts_with(b"%PDF")
        ));
        compiler.request(request(2, "#let broken =")).unwrap();
        let failed = wait_for_revision(&compiler, 2, |event| {
            matches!(event, CompileEvent::Failed(_))
        });
        let CompileEvent::Failed(error) = failed.event else {
            unreachable!()
        };
        assert!(error.raw.contains("expected expression"), "{error:?}");

        compiler
            .request(request(3, "= Recovered\n#pagebreak()\n= Page two"))
            .unwrap();
        let recovered = wait_for_revision(&compiler, 3, |event| {
            matches!(event, CompileEvent::Artifact(_))
        });
        assert!(matches!(
            recovered.event,
            CompileEvent::Artifact(artifact) if artifact.pdf.starts_with(b"%PDF")
        ));
    }

    fn wait_for_revision(
        compiler: &Compiler,
        revision: u64,
        accepts: impl Fn(&CompileEvent) -> bool,
    ) -> CompileResult {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if let Some(result) = compiler.try_recv()
                && result.revision == revision
                && accepts(&result.event)
            {
                return result;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("timed out waiting for watcher revision {revision}");
    }
}
