//! Finite TeX builds; the shared compiler owns publication and PDF inspection.
use super::{CompileRequest, EngineEvent, EngineResult};
mod auxiliary;
mod biber;
mod biblatex;
pub(crate) mod magic;
mod preamble;
use crate::{
    diagnostics::{
        Diagnostic, DiagnosticLocation, DiagnosticReport, DiagnosticSeverity, DiagnosticSource,
    },
    private_workspace::{PrivateSourceMirror, PrivateWorkspace},
    tex::tools::SystemProgram,
};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

const MAX_LOG: u64 = 4 * 1024 * 1024;
const MAX_PDF: u64 = 256 * 1024 * 1024;
// First-use package and format downloads can take several minutes. New edits
// still cancel immediately through the worker; this bounds a stalled build.
const BUILD_TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TexOptions {
    pub(crate) magic: Option<Arc<magic::MagicContext>>,
    pub(crate) engine: crate::tex::settings::BuildEngine,
    pub(crate) command: std::sync::Arc<crate::tool_command::CommandCustomization>,
    pub(crate) executable: PathBuf,
    pub(crate) only_cached: bool,
    pub(crate) synctex: bool,
    pub(crate) show_underfull_box_warnings: bool,
    pub(crate) system: Option<Box<crate::tex::tools::SystemBuildOptions>>,
}

impl TexOptions {
    pub(crate) fn configured(
        settings: &crate::tex::settings::TexSettings,
        tools: &crate::tex::tools::TexTools,
    ) -> Self {
        use crate::tex::settings::BuildEngine;
        Self {
            magic: None,
            command: if settings.build_engine == BuildEngine::Tectonic {
                tools.tectonic.command.clone()
            } else {
                settings.system_command.clone()
            }
            .into(),
            engine: settings.build_engine,
            executable: if settings.build_engine == BuildEngine::Tectonic {
                tools.tectonic.program.clone()
            } else {
                tools
                    .distribution(settings.build_engine)
                    .unwrap_or_else(|| Path::new(settings.build_engine.executable()))
                    .to_owned()
            },
            only_cached: settings.only_cached,
            synctex: settings.synctex,
            show_underfull_box_warnings: settings.show_underfull_box_warnings,
            system: tools.build_options(settings),
        }
    }
}

struct Session {
    entry: PathBuf,
    redirected: bool,
    // Stop the process before its mirror and output are removed.
    child: crate::process::OwnedChild,
    mirror: PrivateSourceMirror,
    _cache_lease: Option<std::sync::RwLockReadGuard<'static, ()>>,
    log: PathBuf,
    pdf: PathBuf,
    revision: u64,
    root: PathBuf,
    source: Arc<str>,
    started: Instant,
    command: Command,
    execution: Execution,
    previous_log: String,
    tectonic_key: Option<TectonicKey>,
    biblatex: Option<Rc<biblatex::Package>>,
    biber_cache: BiberCache,
    engine: crate::tex::settings::BuildEngine,
    synctex: bool,
    show_underfull_box_warnings: bool,
    cache_preamble: bool,
}

pub(super) struct Backend {
    state: BuildState,
    retained: Option<RetainedTectonic>,
}

/// Admission owns the process before its one Started notification is emitted.
/// Moving to Running consumes that notification without a separate flag.
enum BuildState {
    Idle,
    Admitted(Session),
    Running(Session),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DirectPass {
    First,
    Second,
    Final,
}

/// Tectonic and latexmk own their dependency graph. A direct engine has an
/// explicit finite pass budget rather than a counter valid only below three.
enum Execution {
    Tectonic(Box<TectonicAttempt>),
    Latexmk(Option<Box<BiberRetry>>),
    Direct(DirectPass),
}

struct BiberRetry {
    options: TexOptions,
    biber: Option<TectonicBiber>,
}

#[derive(Clone, PartialEq, Eq)]
struct TectonicBiber {
    invocation: SystemProgram,
    automatic: bool,
}

struct TectonicAttempt {
    recipe: BiberRetry,
    pass: TectonicPass,
    biber_job: Option<biber::Job>,
}

enum TectonicPass {
    Converging,
    Seeded(auxiliary::Staged),
    VerifyingBibliography {
        staged: auxiliary::Staged,
        expected: Rc<auxiliary::Files>,
        preamble: Option<preamble::Staged>,
    },
}

#[derive(PartialEq, Eq)]
struct TectonicKey {
    root: PathBuf,
    entry: PathBuf,
    executable: ExecutableIdentity,
    command: Arc<crate::tool_command::CommandCustomization>,
    biber: Option<(TectonicBiber, ExecutableIdentity)>,
}

#[derive(PartialEq, Eq)]
struct ExecutableIdentity {
    file: PathBuf,
    size: u64,
    modified: SystemTime,
    #[cfg(unix)]
    file_id: (u64, u64, i64, i64),
}

impl ExecutableIdentity {
    fn read(path: &Path) -> Option<Self> {
        let file = path.canonicalize().ok()?;
        let metadata = file.metadata().ok()?;
        Some(Self {
            file,
            size: metadata.len(),
            modified: metadata.modified().ok()?,
            #[cfg(unix)]
            file_id: {
                use std::os::unix::fs::MetadataExt;
                (
                    metadata.dev(),
                    metadata.ino(),
                    metadata.ctime(),
                    metadata.ctime_nsec(),
                )
            },
        })
    }
}

impl TectonicKey {
    fn read(
        root: &Path,
        entry: &Path,
        options: &TexOptions,
        biber: Option<&TectonicBiber>,
    ) -> Option<Self> {
        Some(Self {
            root: root.to_owned(),
            entry: entry.to_owned(),
            executable: ExecutableIdentity::read(&options.executable)?,
            command: options.command.clone(),
            biber: match biber {
                Some(biber) => Some((
                    biber.clone(),
                    ExecutableIdentity::read(&biber.invocation.program)?,
                )),
                None => None,
            },
        })
    }
}

struct RetainedTectonic {
    key: TectonicKey,
    biblatex: Option<Rc<biblatex::Package>>,
    cache: Option<PrivateBiberCache>,
    auxiliary: Option<Rc<auxiliary::Files>>,
    biber_output: Option<Rc<biber::Output>>,
    cache_generation: u64,
    preamble: Option<preamble::Cache>,
}

struct BiberLaunch<'a> {
    program: Option<&'a TectonicBiber>,
    runtime: Option<&'a Path>,
    output: Option<&'a Rc<biber::Output>>,
    preamble: Option<&'a preamble::Cache>,
}

#[derive(Clone)]
struct PrivateBiberCache {
    directory: Rc<tempfile::TempDir>,
}

/// A reused cache can fail during a later build. Only the freshly extracted
/// cache consumes this request's retry budget.
#[derive(Default)]
enum BiberCache {
    #[default]
    Default,
    Reused(PrivateBiberCache),
    Retried(PrivateBiberCache),
}

impl BiberCache {
    fn private(&self) -> Option<&PrivateBiberCache> {
        match self {
            Self::Default => None,
            Self::Reused(cache) | Self::Retried(cache) => Some(cache),
        }
    }

    fn path(&self) -> Option<&Path> {
        self.private().map(|cache| cache.directory.path())
    }
}

fn biber_interrupted(bibliography: &str) -> bool {
    bibliography.contains("Can't locate PAR.pm in @INC")
        || bibliography.contains("This is Biber")
            && !bibliography.contains("ERROR - ")
            && !bibliography.contains("Output to ")
}

impl Execution {
    fn needs_rerun_check(&self) -> bool {
        matches!(self, Self::Direct(DirectPass::First | DirectPass::Second))
    }

    fn next_pass(&self, log: &str) -> Option<DirectPass> {
        match self {
            Self::Direct(DirectPass::First) => Some(DirectPass::Second),
            Self::Direct(DirectPass::Second)
                if log.contains("Rerun to get") || log.contains("Label(s) may have changed") =>
            {
                Some(DirectPass::Final)
            }
            _ => None,
        }
    }
}
impl Backend {
    pub(super) fn new() -> Self {
        Self {
            state: BuildState::Idle,
            retained: None,
        }
    }
    pub(super) fn is_running(&self) -> bool {
        !matches!(self.state, BuildState::Idle) || self.is_preparing_preamble()
    }

    pub(super) fn is_preparing_preamble(&self) -> bool {
        self.retained
            .as_ref()
            .and_then(|retained| retained.preamble.as_ref())
            .is_some_and(preamble::Cache::is_preparing)
    }

    pub(super) fn poll_preamble(&mut self) {
        if let Some(cache) = self
            .retained
            .as_mut()
            .and_then(|retained| retained.preamble.as_mut())
        {
            cache.poll();
        }
    }
    pub(super) fn cancel(&mut self) {
        self.state = BuildState::Idle;
    }

    pub(super) fn has_retained_state(&self) -> bool {
        self.retained.is_some()
    }

    pub(super) fn submit(
        &mut self,
        request: &CompileRequest,
        options: &TexOptions,
    ) -> Result<(), String> {
        self.cancel();
        self.state = BuildState::Admitted(
            Session::start(request, options, &mut self.retained)
                .map_err(|e| format!("Could not start TeX build: {e}"))?,
        );
        Ok(())
    }
    pub(super) fn poll(&mut self, current: impl Fn() -> bool) -> Vec<EngineResult> {
        self.poll_preamble();
        if !current() {
            self.cancel();
            return Vec::new();
        }
        if matches!(self.state, BuildState::Admitted(_)) {
            let BuildState::Admitted(session) =
                std::mem::replace(&mut self.state, BuildState::Idle)
            else {
                unreachable!()
            };
            let started = vec![
                EngineResult {
                    revision: session.revision,
                    elapsed: Duration::ZERO,
                    event: EngineEvent::TexResolved(super::TexBuildInfo {
                        entry: session.entry.clone(),
                        engine: session.engine,
                    }),
                },
                EngineResult {
                    revision: session.revision,
                    elapsed: Duration::ZERO,
                    event: EngineEvent::Started,
                },
            ];
            self.state = BuildState::Running(session);
            return started;
        }
        let BuildState::Running(session) = &mut self.state else {
            return Vec::new();
        };
        let status = match session.child.try_wait() {
            Ok(None)
                if session.started.elapsed() < BUILD_TIMEOUT
                    && fs::metadata(&session.log).is_ok_and(|m| m.len() <= MAX_LOG) =>
            {
                return Vec::new();
            }
            Ok(Some(status)) if fs::metadata(&session.log).is_ok_and(|m| m.len() <= MAX_LOG) => {
                Ok(status)
            }
            Ok(Some(_)) => Err("TeX build exceeded the log limit".to_owned()),
            Ok(None) => Err("TeX build exceeded the build time or log limit".to_owned()),
            Err(error) => Err(format!("Could not wait for TeX build: {error}")),
        };
        if status.as_ref().is_ok_and(|status| status.success())
            && session.started.elapsed() < BUILD_TIMEOUT
            && let Execution::Tectonic(attempt) = &mut session.execution
            && attempt
                .biber_job
                .as_mut()
                .is_some_and(biber::Job::lookup_pending)
        {
            return Vec::new();
        }
        if status.as_ref().is_ok_and(|status| status.success())
            && session.execution.needs_rerun_check()
        {
            let log = read_limited(&session.log, MAX_LOG).unwrap_or_default();
            if let Some(next) = session.execution.next_pass(&log) {
                match crate::process::OwnedChild::spawn(&mut session.command) {
                    Ok(child) => {
                        session.child = child;
                        session.execution = Execution::Direct(next);
                        return Vec::new();
                    }
                    Err(error) => {
                        let result = EngineResult {
                            revision: session.revision,
                            elapsed: session.started.elapsed(),
                            event: EngineEvent::Failed(DiagnosticReport::error(error.to_string())),
                        };
                        self.state = BuildState::Idle;
                        return vec![result];
                    }
                }
            }
        }
        let console = read_limited(&session.log, MAX_LOG).unwrap_or_default();
        let pdf = status
            .as_ref()
            .is_ok_and(|status| status.success())
            .then(|| read_pdf(&session.pdf));
        let auxiliary = pdf
            .as_ref()
            .is_some_and(Result::is_ok)
            .then(|| session.read_auxiliary(&console))
            .flatten();
        if !current() {
            self.cancel();
            return Vec::new();
        }
        if status.is_ok() {
            let bibliography = self
                .retained
                .as_ref()
                .and_then(|memo| memo.biber_output.as_ref());
            match session.verify_seed(auxiliary.as_ref(), bibliography, &console) {
                Ok(true) => return Vec::new(),
                Ok(false) => {}
                Err(error) => {
                    let result = EngineResult {
                        revision: session.revision,
                        elapsed: session.started.elapsed(),
                        event: EngineEvent::Failed(DiagnosticReport::error(error.to_string())),
                    };
                    self.state = BuildState::Idle;
                    return vec![result];
                }
            }
        }
        let mut recovery_failure = None;
        if status.as_ref().is_ok_and(|status| !status.success()) {
            match session.retry_biber(&console, &mut self.retained) {
                Ok(true) => return Vec::new(),
                Ok(false) => {}
                Err(error) => recovery_failure = Some(error.to_string()),
            }
        }
        let BuildState::Running(mut session) = std::mem::replace(&mut self.state, BuildState::Idle)
        else {
            unreachable!()
        };
        let latexmk = matches!(session.execution, Execution::Latexmk(_));
        let tectonic = matches!(session.execution, Execution::Tectonic(_));
        let final_log = latexmk
            .then(|| read_limited(&session.pdf.with_extension("log"), MAX_LOG).ok())
            .flatten();
        let mut report = diagnostics(
            final_log.as_deref().unwrap_or(&console),
            session.mirror.path(),
            &session.source,
        );
        let biber_output = if pdf.as_ref().is_some_and(Result::is_ok) {
            session.biber_outcome()
        } else {
            biber::Outcome::Unavailable
        };
        let bibliography_log = if latexmk || tectonic {
            read_limited(&session.pdf.with_extension("blg"), MAX_LOG).unwrap_or_default()
        } else {
            String::new()
        };
        if latexmk {
            report
                .diagnostics
                .extend(bibliography_diagnostics(&bibliography_log));
        } else if tectonic {
            add_tectonic_tool_diagnostics(&mut report, &console, &bibliography_log);
        }
        report.raw = std::mem::take(&mut session.previous_log);
        if report.raw.is_empty() {
            report.raw = console;
        } else {
            append_raw_log(&mut report.raw, "Retry", &console);
        }
        if let Some(log) = final_log.as_deref() {
            append_raw_log(&mut report.raw, "Final TeX log", log);
        }
        append_raw_log(&mut report.raw, "Bibliography log", &bibliography_log);
        if let Some(biblatex) = &session.biblatex {
            append_raw_log(
                &mut report.raw,
                "BibLaTeX",
                &format!("{} from Biber's TeX Live installation", biblatex.version()),
            );
        }
        let biber_output = match biber_output {
            biber::Outcome::Reused(output) => {
                append_raw_log(
                    &mut report.raw,
                    "Biber",
                    "Reused output from identical bibliography inputs.",
                );
                Some(output)
            }
            biber::Outcome::Completed(output) => Some(output),
            biber::Outcome::Unavailable => None,
        };
        report.diagnostics.retain(|diagnostic| {
            compiler_diagnostic_visible(diagnostic, session.show_underfull_box_warnings)
        });
        for diagnostic in &mut report.diagnostics {
            if diagnostic.provider.as_deref() == Some("Tectonic") {
                diagnostic.provider = Some(session.engine.label().into());
            }
            if session.redirected && matches!(diagnostic.source, DiagnosticSource::Main) {
                diagnostic.source = DiagnosticSource::File(session.entry.clone());
            }
            if let DiagnosticSource::File(path) = &mut diagnostic.source {
                let candidate = if path.is_absolute() {
                    path.clone()
                } else {
                    session.mirror.path().parent().unwrap().join(&*path)
                };
                let candidate = candidate.canonicalize().unwrap_or(candidate);
                if candidate == session.mirror.path() {
                    diagnostic.source = DiagnosticSource::Main;
                } else {
                    *path = candidate
                        .strip_prefix(session.mirror.mirror_root())
                        .map(|relative| session.root.join(relative))
                        .unwrap_or(candidate);
                }
            }
        }
        if !current() {
            return Vec::new();
        }
        if matches!(
            &session.execution,
            Execution::Tectonic(attempt)
                if matches!(&attempt.pass, TectonicPass::VerifyingBibliography { preamble: Some(_), .. })
        ) {
            append_raw_log(
                &mut report.raw,
                "Tectonic",
                "Restored the compiled LaTeX preamble.",
            );
        }
        let event = match pdf {
            Some(Ok(pdf)) => {
                let tex_labels = auxiliary::compiled_labels(
                    &session.pdf,
                    auxiliary
                        .as_ref()
                        .and_then(|files| files.main_aux(&session.pdf)),
                )
                .map(Arc::new);
                if let Some(key) = &session.tectonic_key {
                    let cache = session.biber_cache.private().cloned();
                    let preamble = if biber_output.is_some() && auxiliary.is_some() {
                        self.retained
                            .as_mut()
                            .filter(|retained| &retained.key == key)
                            .and_then(|retained| retained.preamble.take())
                            .or_else(|| {
                                report
                                    .diagnostics
                                    .is_empty()
                                    .then(|| session.prepare_preamble())
                                    .flatten()
                            })
                    } else {
                        None
                    };
                    self.retained = (session.biblatex.is_some()
                        || cache.is_some()
                        || auxiliary.is_some()
                        || biber_output.is_some())
                    .then_some(RetainedTectonic {
                        key: session.tectonic_key.unwrap(),
                        biblatex: session.biblatex,
                        cache,
                        auxiliary: auxiliary.map(Rc::new),
                        biber_output,
                        cache_generation: crate::tex::tools::biber_cache_generation(),
                        preamble,
                    });
                }
                EngineEvent::Pdf {
                    tex_labels,
                    synctex: session
                        .synctex
                        .then(|| {
                            [true, false].into_iter().find_map(|compressed| {
                                let path = session.pdf.with_extension(if compressed {
                                    "synctex.gz"
                                } else {
                                    "synctex"
                                });
                                let metadata = fs::metadata(&path).ok()?;
                                if metadata.len() > 64 * 1024 * 1024 {
                                    return None;
                                }
                                Some(Arc::new(crate::synctex::Artifact {
                                    data: fs::read(path).ok()?.into(),
                                    compressed,
                                    root: session.root.clone(),
                                    mirror: session.mirror.mirror_root().to_owned(),
                                }))
                            })
                        })
                        .flatten(),
                    pdf,
                    diagnostics: report,
                }
            }
            Some(Err(error)) => EngineEvent::Failed(DiagnosticReport::error(error)),
            None => {
                if let Some(error) = recovery_failure {
                    append_raw_log(&mut report.raw, "Build retry failed", &error);
                }
                if !report
                    .diagnostics
                    .iter()
                    .any(|d| d.severity == DiagnosticSeverity::Error)
                {
                    let message = if latexmk
                        && let Some(line) = report.raw.lines().rev().find(|line| {
                            line.contains("Command for 'biber ") && line.contains("return code")
                        }) {
                        format!("Biber failed: {}", line.trim())
                    } else {
                        status.map_or_else(|e| e, |s| format!("TeX build exited with {s}"))
                    };
                    report
                        .diagnostics
                        .extend(DiagnosticReport::error(message).diagnostics);
                }
                EngineEvent::Failed(report)
            }
        };
        vec![EngineResult {
            revision: session.revision,
            elapsed: session.started.elapsed(),
            event,
        }]
    }

    #[cfg(test)]
    fn session(&self) -> Option<&Session> {
        match &self.state {
            BuildState::Admitted(session) | BuildState::Running(session) => Some(session),
            BuildState::Idle => None,
        }
    }

    #[cfg(test)]
    fn session_mut(&mut self) -> Option<&mut Session> {
        match &mut self.state {
            BuildState::Admitted(session) | BuildState::Running(session) => Some(session),
            BuildState::Idle => None,
        }
    }
}
impl Session {
    fn start(
        request: &CompileRequest,
        options: &TexOptions,
        retained: &mut Option<RetainedTectonic>,
    ) -> std::io::Result<Self> {
        let context = options.magic.as_deref();
        let prepared = magic::prepare(request, options).map_err(std::io::Error::other)?;
        let request = prepared.request.as_ref();
        let options = prepared.options.as_ref();
        let standard_engine = options.engine != crate::tex::settings::BuildEngine::Tectonic;
        if !standard_engine {
            options
                .command
                .validate_for_tool(crate::toolchain::ToolKind::Tectonic)
                .map_err(std::io::Error::other)?;
        }
        let cache_lease = Some(crate::tex::tools::acquire_build_cache()?);
        let private = PrivateWorkspace::open(&request.input.project_root)?;
        let mirror = private.mirrored_source(
            &request.input.source_dir,
            &request.input.display_name,
            &request.input.source,
        )?;
        for (path, source) in &prepared.overlays {
            mirror.overlay_source(path, source)?;
        }
        let output = mirror.session_dir().join("output");
        fs::create_dir(&output)?;
        let log = mirror.session_dir().join("tex-output.log");
        let pdf = output
            .join(mirror.path().file_name().unwrap())
            .with_extension("pdf");
        let biber = context.filter(|_| !standard_engine).and_then(|context| {
            context.tools.biber.clone().map(|program| TectonicBiber {
                invocation: SystemProgram {
                    program,
                    arguments: context.settings.biber.arguments.clone(),
                },
                automatic: context.settings.biber.executable.trim().is_empty(),
            })
        });
        let tectonic_key = (!standard_engine)
            .then(|| {
                TectonicKey::read(
                    private.project_root(),
                    &prepared.entry,
                    options,
                    biber.as_ref(),
                )
            })
            .flatten();
        let cache_preamble = !standard_engine
            && allows_tectonic_reuse(&options.command)
            && context.is_some_and(|context| {
                context.tools.tectonic.origin == crate::toolchain::ToolOrigin::Bundled
                    && context.tools.tectonic.program == options.executable
            });
        if retained
            .as_ref()
            .is_some_and(|previous| Some(&previous.key) != tectonic_key.as_ref())
        {
            *retained = None;
        }
        let biblatex = match (
            retained.as_ref().and_then(|memo| memo.biblatex.as_ref()),
            biber.as_ref(),
        ) {
            (Some(package), Some(biber))
                if package.stage(&biber.invocation.program, mirror.path().parent().unwrap())? =>
            {
                Some(package.clone())
            }
            _ => None,
        };
        let mut biber_cache = BiberCache::Default;
        if let Some(memo) = retained.as_mut() {
            if memo.cache_generation != crate::tex::tools::biber_cache_generation()
                || memo
                    .cache
                    .as_ref()
                    .is_some_and(|cache| !cache.directory.path().is_dir())
            {
                memo.cache = None;
                memo.biber_output = None;
            }
            if let Some(cache) = &memo.cache {
                biber_cache = BiberCache::Reused(cache.clone());
            }
            if let Some(cached) = &mut memo.preamble {
                let inputs = cache_preamble
                    .then(|| {
                        preamble::Inputs::read(
                            &request.input.source,
                            &prepared.entry,
                            biblatex.as_deref().zip(mirror.path().parent()),
                        )
                    })
                    .flatten();
                if inputs.as_ref().is_some_and(|inputs| cached.matches(inputs)) {
                    cached.poll();
                } else {
                    memo.preamble = None;
                }
            }
        }
        let source_dir = mirror.path().parent().unwrap();
        let previous_bibliography = retained
            .as_ref()
            .and_then(|previous| previous.biber_output.as_ref());
        let pass = retained
            .as_ref()
            .and_then(|previous| {
                let files = previous.auxiliary.as_ref()?;
                // A known change rules out the speculative pass. The
                // converging build still checks its exact fresh inputs.
                if previous_bibliography.is_some_and(|output| output.has_changed_source(source_dir))
                {
                    return None;
                }
                let staged = files.stage(source_dir).ok()?;
                Some(match previous_bibliography {
                    Some(_) => TectonicPass::VerifyingBibliography {
                        staged,
                        expected: files.clone(),
                        preamble: None,
                    },
                    None => TectonicPass::Seeded(staged),
                })
            })
            .unwrap_or(TectonicPass::Converging);
        let biber_launch = BiberLaunch {
            program: biber.as_ref(),
            runtime: biber_cache.path(),
            output: previous_bibliography,
            preamble: retained.as_ref().and_then(|memo| memo.preamble.as_ref()),
        };
        let (command, child, execution) =
            launch(options, mirror.path(), &output, &log, biber_launch, pass)?;
        Ok(Self {
            entry: prepared.entry,
            redirected: prepared.redirected,
            child,
            command,
            execution,
            previous_log: String::new(),
            tectonic_key,
            biblatex,
            biber_cache,
            engine: options.engine,
            synctex: options.synctex,
            show_underfull_box_warnings: options.show_underfull_box_warnings,
            cache_preamble,
            mirror,
            _cache_lease: cache_lease,
            log,
            pdf,
            revision: request.revision,
            root: private.project_root().to_owned(),
            source: request.input.source.clone(),
            started: Instant::now(),
        })
    }

    fn prepare_preamble(&self) -> Option<preamble::Cache> {
        let Execution::Tectonic(attempt) = &self.execution else {
            return None;
        };
        if !self.cache_preamble {
            return None;
        }
        let inputs = preamble::Inputs::read(
            &self.source,
            &self.entry,
            self.biblatex.as_deref().zip(self.mirror.path().parent()),
        )?;
        let workspace = PrivateWorkspace::open(&self.root).ok()?;
        let package = self.biblatex.as_deref().zip(
            attempt
                .recipe
                .biber
                .as_ref()
                .map(|biber| biber.invocation.program.as_path()),
        );
        Some(preamble::Cache::prepare(
            inputs,
            &workspace,
            &self.entry,
            &attempt.recipe.options.executable,
            package,
        ))
    }

    fn read_auxiliary(&self, console: &str) -> Option<auxiliary::Files> {
        let Execution::Tectonic(attempt) = &self.execution else {
            return None;
        };
        if self.tectonic_key.is_none()
            || !allows_tectonic_reuse(&attempt.recipe.options.command)
            || console.contains("TeX rerun seems needed")
        {
            return None;
        }
        auxiliary::Files::read(&self.pdf, self.mirror.path().parent()?)
    }

    fn biber_outcome(&self) -> biber::Outcome {
        match &self.execution {
            Execution::Tectonic(attempt) if self.tectonic_key.is_some() => attempt
                .biber_job
                .as_ref()
                .map_or(biber::Outcome::Unavailable, biber::Job::finish),
            _ => biber::Outcome::Unavailable,
        }
    }

    // A seeded run still converges using Tectonic's own dependency graph. If
    // it removed a generated input or failed, discard it and restart clean.
    // A clean attempt cannot take this transition again.
    fn verify_seed(
        &mut self,
        auxiliary: Option<&auxiliary::Files>,
        bibliography: Option<&Rc<biber::Output>>,
        console: &str,
    ) -> std::io::Result<bool> {
        let Execution::Tectonic(attempt) = &mut self.execution else {
            return Ok(false);
        };
        let accepted = match &attempt.pass {
            TectonicPass::Converging => return Ok(false),
            TectonicPass::Seeded(staged) => {
                auxiliary.is_some_and(|files| staged.regenerated_in(files))
            }
            // The first TeX pass used the previous Biber output. Accept it only
            // if the job replayed that output and the entire generated state
            // matched. Tectonic's ordinary passes handle every other case.
            TectonicPass::VerifyingBibliography {
                expected, preamble, ..
            } => {
                attempt.biber_job.as_ref().is_some_and(biber::Job::reused)
                    && auxiliary == Some(expected.as_ref())
                    && preamble.as_ref().is_none_or(preamble::Staged::current)
            }
        };
        if accepted {
            return Ok(false);
        }
        if self.started.elapsed() >= BUILD_TIMEOUT {
            return Err(std::io::Error::other(
                "TeX build exceeded the build time limit",
            ));
        }
        attempt.pass = TectonicPass::Converging;
        let output = self.mirror.session_dir().join("converging-output");
        let log = self.mirror.session_dir().join("converging-output.log");
        fs::create_dir(&output)?;
        let launched = launch(
            &attempt.recipe.options,
            self.mirror.path(),
            &output,
            &log,
            BiberLaunch {
                program: attempt.recipe.biber.as_ref(),
                runtime: self.biber_cache.path(),
                output: bibliography,
                preamble: None,
            },
            TectonicPass::Converging,
        )?;
        append_raw_log(
            &mut self.previous_log,
            "Tectonic",
            "The previous auxiliary files could not be reused. Running a clean build.",
        );
        append_raw_log(&mut self.previous_log, "Seeded attempt", console);
        self.replace_attempt(launched, output, log);
        Ok(true)
    }

    fn replace_attempt(
        &mut self,
        (command, child, execution): (Command, crate::process::OwnedChild, Execution),
        output: PathBuf,
        log: PathBuf,
    ) {
        self.pdf = output.join(self.pdf.file_name().unwrap());
        self.log = log;
        self.command = command;
        self.child = child;
        self.execution = execution;
    }

    fn retry_biber(
        &mut self,
        console: &str,
        retained: &mut Option<RetainedTectonic>,
    ) -> std::io::Result<bool> {
        if self.started.elapsed() >= BUILD_TIMEOUT {
            return Ok(false);
        }
        let (retry, package, bibliography) = match &self.execution {
            Execution::Tectonic(attempt)
                if console.contains("the external tool exited with an error code") =>
            {
                let retry = &attempt.recipe;
                let mut package = None;
                if self.biblatex.is_none()
                    && let Some(biber) = &retry.biber
                    && uses_default_tectonic_packages(&retry.options.command.arguments)
                    && let Some(matching) = biblatex::Package::stage_matching(
                        &biber.invocation.program,
                        console,
                        self.mirror.path().parent().unwrap(),
                        &self.root,
                    )?
                {
                    package = Some(matching);
                }
                if package.is_none()
                    && (matches!(self.biber_cache, BiberCache::Retried(_))
                        || !biber_interrupted(console))
                {
                    return Ok(false);
                }
                (retry, package, String::new())
            }
            Execution::Latexmk(Some(retry))
                if console
                    .lines()
                    .any(|line| line.starts_with("Latexmk: Error return from 'biber ")) =>
            {
                let bibliography =
                    read_limited(&self.pdf.with_extension("blg"), MAX_LOG).unwrap_or_default();
                if !biber_interrupted(&bibliography) {
                    return Ok(false);
                }
                (retry.as_ref(), None, bibliography)
            }
            _ => return Ok(false),
        };
        let session = self.mirror.session_dir();
        let recovery_cache = if package.is_some() {
            None
        } else {
            if let Some(memo) = retained {
                memo.cache = None;
                memo.biber_output = None;
            }
            Some(PrivateBiberCache {
                directory: Rc::new(PrivateWorkspace::open(&self.root)?.temp_dir("biber-cache-")?),
            })
        };
        let prefix = if package.is_some() {
            "biblatex-output"
        } else {
            "retry-output"
        };
        let output = session.join(prefix);
        let log = session.join(format!("{prefix}.log"));
        fs::create_dir(&output)?;
        let cache_path = recovery_cache
            .as_ref()
            .map(|cache| cache.directory.path())
            .or(self.biber_cache.path());
        let launched = launch(
            &retry.options,
            self.mirror.path(),
            &output,
            &log,
            BiberLaunch {
                program: retry.biber.as_ref(),
                runtime: cache_path,
                output: None,
                preamble: None,
            },
            TectonicPass::Converging,
        )?;
        let reason = if let Some(package) = package {
            let message = format!(
                "Retrying Tectonic with BibLaTeX {} from Biber's TeX Live installation.",
                package.version()
            );
            self.biblatex = Some(package);
            message
        } else {
            "Biber stopped before writing the bibliography. Retrying with a fresh extraction cache."
                .into()
        };
        append_raw_log(&mut self.previous_log, "Build retry", &reason);
        append_raw_log(&mut self.previous_log, "Previous attempt", console);
        append_raw_log(
            &mut self.previous_log,
            "Previous bibliography log",
            &bibliography,
        );
        self.replace_attempt(launched, output, log);
        if let Some(cache) = recovery_cache {
            self.biber_cache = BiberCache::Retried(cache);
        }
        Ok(true)
    }
}

fn allows_tectonic_reuse(command: &crate::tool_command::CommandCustomization) -> bool {
    command.directory.is_empty()
        && command.environment.trim() == "{}"
        && shlex::split(&command.arguments).is_some_and(|arguments| {
            arguments
                .iter()
                .any(|argument| matches!(argument.as_str(), "--keep-intermediates" | "-k"))
                && arguments.iter().all(|argument| {
                    !matches!(
                        argument.split('=').next().unwrap_or(argument),
                        "--reruns"
                            | "-r"
                            | "--hide"
                            | "-Z"
                            | "--format"
                            | "-f"
                            | "--bundle"
                            | "-b"
                            | "--makefile-rules"
                    )
                })
        })
}

fn uses_default_tectonic_packages(arguments: &str) -> bool {
    shlex::split(arguments).is_some_and(|arguments| {
        !arguments.iter().any(|argument| {
            let option = argument.split('=').next().unwrap_or(argument);
            matches!(option, "--bundle" | "-b" | "--format" | "-f")
        })
    })
}

fn launch(
    options: &TexOptions,
    entry: &Path,
    output: &Path,
    log: &Path,
    biber: BiberLaunch<'_>,
    mut pass: TectonicPass,
) -> std::io::Result<(Command, crate::process::OwnedChild, Execution)> {
    let standard_engine = options.engine != crate::tex::settings::BuildEngine::Tectonic;
    let latexmk = standard_engine
        && options
            .system
            .as_ref()
            .is_some_and(|system| system.driver == crate::tex::settings::BuildDriver::Latexmk);
    let mut command = if latexmk {
        latexmk_command(options, entry, output)?
    } else {
        let mut command = Command::new(&options.executable);
        if standard_engine {
            crate::tex::settings::validate_engine_arguments(&options.command.arguments)
                .map_err(std::io::Error::other)?;
            command
                .args([
                    "-interaction=nonstopmode",
                    "-halt-on-error",
                    "-file-line-error",
                    "-no-shell-escape",
                ])
                .arg(format!("-output-directory={}", output.display()));
            if options.synctex {
                command.arg("-synctex=1");
            }
        } else {
            command
                .args(options.synctex.then_some("--synctex"))
                .arg("--outdir")
                .arg(output);
            if options.only_cached {
                command.arg("--only-cached");
            }
        }
        command
            .arg(entry)
            .current_dir(entry.parent().unwrap())
            .env("NO_COLOR", "1")
            .env("LC_ALL", "C");
        options.command.apply(&mut command)?;
        command
    };
    let mut biber_job = None;
    if let Some(selection) = biber.program.filter(|_| !standard_engine) {
        let program = &selection.invocation;
        if selection.automatic
            && program.program.is_absolute()
            && program
                .program
                .file_name()
                .is_some_and(|name| name == "biber")
            && program.arguments.trim().is_empty()
            && allows_tectonic_reuse(&options.command)
        {
            biber_job = biber::Job::prepare(
                output,
                entry,
                &program.program,
                biber.output,
                matches!(pass, TectonicPass::VerifyingBibliography { .. }),
            )
            .unwrap_or(None);
        }
        let launcher = if biber_job.is_some() {
            &program.program
        } else {
            &crate::tex::tools::biber_launcher(&program.program, &output.with_extension("biber"))?
        };
        configure_tectonic_biber(
            &mut command,
            output,
            launcher,
            &program.arguments,
            biber_job.as_ref().map(biber::Job::bin),
        )?;
    }
    pass = match pass {
        TectonicPass::VerifyingBibliography { staged, .. } if biber_job.is_none() => {
            TectonicPass::Seeded(staged)
        }
        TectonicPass::VerifyingBibliography {
            staged, expected, ..
        } => {
            command.args(["--reruns", "0"]);
            let preamble = biber.preamble.and_then(|cache| cache.stage(entry).ok()?);
            if let Some(replayed) = &preamble {
                command.arg("--format").arg(replayed.name());
            }
            TectonicPass::VerifyingBibliography {
                staged,
                expected,
                preamble,
            }
        }
        pass => pass,
    };
    if standard_engine {
        let paths = options
            .executable
            .parent()
            .into_iter()
            .map(Path::to_path_buf)
            .chain(
                std::env::var_os("PATH")
                    .into_iter()
                    .flat_map(|path| std::env::split_paths(&path).collect::<Vec<_>>()),
            );
        if let Ok(paths) = std::env::join_paths(paths) {
            // Respect an explicitly customized PATH. Otherwise include the
            // discovered TeX bin for xdvipdfmx, kpsewhich and makeindex.
            if !command.get_envs().any(|(name, _)| name == "PATH") {
                command.env("PATH", paths);
            }
        }
    }
    if let Some(cache) = biber.runtime {
        command
            .env_remove("PAR_TMPDIR")
            .env("PAR_GLOBAL_TMPDIR", cache);
    }
    if let TectonicPass::VerifyingBibliography {
        preamble: Some(preamble),
        ..
    } = &pass
        && let Some(job) = &mut biber_job
    {
        job.start_lookup(&command);
        let _ = job.use_replay_launcher(&mut command, preamble.launcher());
    }
    let logs = File::create(log)?;
    command
        .stdin(Stdio::null())
        .stdout(logs.try_clone()?)
        .stderr(logs);
    let child = crate::process::OwnedChild::spawn(&mut command)?;
    let retry = || {
        Box::new(BiberRetry {
            options: TexOptions {
                magic: None,
                ..options.clone()
            },
            biber: biber.program.cloned(),
        })
    };
    Ok((
        command,
        child,
        if latexmk {
            Execution::Latexmk(biber.runtime.is_none().then(retry))
        } else if standard_engine {
            Execution::Direct(DirectPass::First)
        } else {
            Execution::Tectonic(Box::new(TectonicAttempt {
                recipe: *retry(),
                pass,
                biber_job,
            }))
        },
    ))
}

fn configure_tectonic_biber(
    command: &mut Command,
    output: &Path,
    program: &Path,
    arguments: &str,
    job_bin: Option<&Path>,
) -> std::io::Result<()> {
    let directory = program
        .parent()
        .ok_or_else(|| std::io::Error::other("Biber has no tool directory"))?;
    #[cfg(unix)]
    let bin = if program.file_name().is_some_and(|name| name == "biber")
        && arguments.trim().is_empty()
        && crate::toolchain::is_executable(program)
    {
        // PAR-packaged Biber needs to find its own archive by name during
        // extraction. Resolve the real executable directly whenever possible.
        directory.to_owned()
    } else {
        use std::os::unix::fs::PermissionsExt;
        let invalid = std::io::Error::other;
        let program = program
            .to_str()
            .ok_or_else(|| invalid("Biber path must be Unicode"))?;
        crate::tex::settings::SystemTool {
            executable: program.into(),
            arguments: arguments.into(),
        }
        .validate("Biber")
        .map_err(std::io::Error::other)?;
        let arguments =
            shlex::split(arguments).ok_or_else(|| invalid("Invalid Biber arguments"))?;
        let invocation =
            shlex::try_join(std::iter::once(program).chain(arguments.iter().map(String::as_str)))
                .map_err(std::io::Error::other)?;
        let directory = directory
            .to_str()
            .ok_or_else(|| invalid("Biber directory must be Unicode"))?;
        let directory = shlex::try_quote(directory).map_err(std::io::Error::other)?;
        let bin = output.join("biber-bin");
        fs::create_dir(&bin)?;
        let launcher = bin.join("biber");
        // Tectonic invokes "biber" by name. This private launcher supplies
        // only the user's literal tool arguments and the received argv.
        fs::write(
            &launcher,
            format!("#!/bin/sh\nPATH={directory}:\"$PATH\" exec {invocation} \"$@\"\n"),
        )?;
        fs::set_permissions(launcher, fs::Permissions::from_mode(0o700))?;
        bin
    };
    #[cfg(not(unix))]
    let bin = {
        let _ = (output, arguments);
        directory.to_owned()
    };
    let path = command
        .get_envs()
        .find(|(key, _)| *key == "PATH")
        .and_then(|(_, value)| value.map(std::ffi::OsStr::to_owned))
        .or_else(|| std::env::var_os("PATH"));
    let paths = job_bin
        .into_iter()
        .map(Path::to_owned)
        .chain(std::iter::once(bin))
        .chain(path.iter().flat_map(std::env::split_paths));
    command.env(
        "PATH",
        std::env::join_paths(paths).map_err(std::io::Error::other)?,
    );
    Ok(())
}
/// latexmk owns only the finite dependency/rerun graph; the editor retains
/// lifecycle, output locations, source overlays, cancellation and publication.
fn latexmk_command(options: &TexOptions, entry: &Path, output: &Path) -> std::io::Result<Command> {
    use crate::tex::settings::{BuildEngine, SystemTool};
    let invalid = std::io::Error::other;
    let system = options
        .system
        .as_ref()
        .ok_or_else(|| invalid("Missing system build settings"))?;
    let driver = system.latexmk.as_ref().ok_or_else(|| invalid("latexmk was not found. Install latexmk with your TeX distribution, refresh tools, or choose Direct engine in Settings"))?;
    SystemTool {
        executable: driver.program.to_string_lossy().into_owned(),
        arguments: driver.arguments.clone(),
    }
    .validate("latexmk")
    .map_err(std::io::Error::other)?;
    crate::tex::settings::validate_engine_arguments(&options.command.arguments)
        .map_err(std::io::Error::other)?;
    let mut command = Command::new(&driver.program);
    let mode = match options.engine {
        BuildEngine::PdfLatex => ("-pdf", "pdflatex"),
        BuildEngine::XeLatex => ("-pdfxe", "xelatex"),
        BuildEngine::LuaLatex => ("-pdflua", "lualatex"),
        BuildEngine::Tectonic => return Err(invalid("latexmk does not drive Tectonic")),
    };
    let engine = literal_tool_command(&options.executable, &options.command.arguments)?;
    let bibliography = [(&system.bibtex, "bibtex"), (&system.biber, "biber")]
        .into_iter()
        .map(|(tool, name)| {
            SystemTool {
                executable: tool.program.to_string_lossy().into_owned(),
                arguments: tool.arguments.clone(),
            }
            .validate(if name == "biber" { "Biber" } else { "BibTeX" })
            .map_err(std::io::Error::other)?;
            let launcher = if name == "biber" && system.bibliography_enabled {
                crate::tex::tools::biber_launcher(&tool.program, &output.with_extension("biber"))?
            } else {
                tool.program.clone()
            };
            let text = literal_tool_command(&launcher, &tool.arguments)?;
            Ok(format!(
                "${name} = {};",
                perl_string(&format!("{text} %O %S"))
            ))
        })
        .collect::<std::io::Result<Vec<_>>>()?
        .join(" ");
    command.args(["-norc", "-pvc-", "-pv-", "-view=none", "-f-", mode.0])
        .arg(format!("-outdir={}", output.display()))
        .arg(format!("-auxdir={}", output.display()))
        .arg("-e").arg(format!("$max_repeat = 5; ${} = {}; {bibliography}", mode.1, perl_string(&format!("{engine} -interaction=nonstopmode -halt-on-error -file-line-error -no-shell-escape %O %S"))));
    if options.synctex {
        command.arg("-synctex=1");
    }
    if !system.bibliography_enabled {
        command.arg("-bibtex-");
    }
    command
        .arg(entry)
        .current_dir(entry.parent().unwrap())
        .env("NO_COLOR", "1")
        .env("LC_ALL", "C");
    // These environment and working-directory edits apply to the finite build
    // and its children; engine argv is already in its quoted command above.
    let mut custom = options.command.as_ref().clone();
    custom.arguments = driver.arguments.clone();
    custom.apply(&mut command)?;
    Ok(command)
}

fn literal_tool_command(program: &Path, arguments: &str) -> std::io::Result<String> {
    let invalid = std::io::Error::other;
    let program = program
        .to_str()
        .ok_or_else(|| invalid("latexmk tool paths must be Unicode"))?;
    std::iter::once(program.to_owned())
        .chain(
            shlex::split(arguments)
                .ok_or_else(|| invalid("Tool arguments contain an unmatched quote"))?,
        )
        .map(|token| {
            // latexmk substitutes percent markers before invoking the command.
            // Double literal percent signs before adding its own %O/%S fields.
            shlex::try_quote(&token.replace('%', "%%"))
                .map(|v| v.into_owned())
                .map_err(std::io::Error::other)
        })
        .collect::<std::io::Result<Vec<_>>>()
        .map(|tokens| tokens.join(" "))
}
fn perl_string(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

fn read_limited(path: &Path, limit: u64) -> std::io::Result<String> {
    let mut bytes = Vec::new();
    File::open(path)?.take(limit).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
fn read_pdf(path: &Path) -> Result<Arc<[u8]>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(MAX_PDF + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("TeX build produced no readable PDF: {e}"))?;
    if bytes.len() as u64 > MAX_PDF || !bytes.starts_with(b"%PDF-") {
        return Err("TeX build produced an invalid or oversized PDF".into());
    }
    Ok(bytes.into())
}

fn append_raw_log(raw: &mut String, label: &str, log: &str) {
    if !log.is_empty() {
        raw.push_str("\n--- ");
        raw.push_str(label);
        raw.push_str(" ---\n");
        raw.push_str(log);
    }
}

fn compiler_diagnostic_visible(diagnostic: &Diagnostic, show_underfull: bool) -> bool {
    show_underfull
        || diagnostic.severity != DiagnosticSeverity::Warning
        || !["Underfull \\hbox", "Underfull \\vbox"]
            .iter()
            .any(|prefix| diagnostic.message.starts_with(prefix))
}

fn bibliography_diagnostics(log: &str) -> Vec<Diagnostic> {
    let biber = log.contains("This is Biber")
        || log.contains("Running external tool biber")
        || log
            .lines()
            .any(|line| line.contains(" INFO - ") || biblatex::mismatch(line).is_some());
    log.lines()
        .filter_map(|line| {
            let (severity, message) = if let Some((_, message)) = line.split_once("ERROR - ") {
                (DiagnosticSeverity::Error, message)
            } else if let Some((_, message)) = line.split_once("WARN - ") {
                (DiagnosticSeverity::Warning, message)
            } else {
                (DiagnosticSeverity::Warning, line.strip_prefix("Warning--")?)
            };
            let mut diagnostic = Diagnostic {
                correction: None,
                provider: Some(if biber { "Biber" } else { "BibTeX" }.into()),
                severity,
                source: DiagnosticSource::Global,
                location: None,
                message: message.trim().into(),
                details: Vec::new(),
            };
            if biber
                && severity == DiagnosticSeverity::Error
                && biblatex::mismatch(message).is_some()
            {
                describe_biber_mismatch(&mut diagnostic, log);
            }
            Some(diagnostic)
        })
        .collect()
}

fn add_tectonic_tool_diagnostics(report: &mut DiagnosticReport, console: &str, blg: &str) {
    const STDOUT: &str = "the external tool exited with an error code; its stdout was:";
    const STDERR: &str = "its stderr was:";
    const EXIT: &str = "the external tool exited with error code ";
    let mut tools = tectonic_bibliography_diagnostics(if blg.is_empty() { console } else { blg });
    if let Some((_, output)) = console.split_once(STDOUT)
        && let Some((stdout, rest)) = output.split_once("error: its stderr was:")
        && let Some((stderr, exit)) = rest.rsplit_once("\nerror: ")
        && let Some(code) = exit
            .strip_prefix(EXIT)
            .and_then(|s| s.lines().next())
            .and_then(|s| s.trim().parse::<i32>().ok())
    {
        report.diagnostics.retain(|d| {
            d.location.is_some()
                || d.severity != DiagnosticSeverity::Error
                || !(matches!(d.message.as_str(), STDOUT | STDERR) || d.message.starts_with(EXIT))
        });
        let status = format!("External tool exited with code {code}");
        if let Some(error) = tools
            .iter_mut()
            .find(|d| d.severity == DiagnosticSeverity::Error)
        {
            error.details.push(status);
        } else {
            let detail = stderr
                .lines()
                .rev()
                .chain(stdout.lines().rev())
                .map(str::trim)
                .find(|s| !s.trim_matches('=').is_empty() && !s.starts_with("INFO - "));
            let biber = detail
                .is_some_and(|line| line.starts_with("biber:") || line.contains("/biber:"))
                || console.contains("Running external tool biber")
                || stdout.contains("This is Biber");
            let mut message = detail.unwrap_or(&status).to_owned();
            let mut details = Vec::new();
            if detail.is_some() {
                details.push(status);
                if biber && message.contains("binary with lipo failed") {
                    details.push(message);
                    message = "Biber could not unpack its macOS executable with lipo. Choose a compatible Biber in Settings → TeX tools.".into();
                }
            }
            tools.push(Diagnostic {
                correction: None,
                provider: Some(if biber { "Biber" } else { "Tectonic" }.into()),
                severity: DiagnosticSeverity::Error,
                source: DiagnosticSource::Global,
                location: None,
                message,
                details,
            });
        }
    }
    tools.append(&mut report.diagnostics);
    report.diagnostics = tools;
}

fn tectonic_bibliography_diagnostics(log: &str) -> Vec<Diagnostic> {
    if let Some(detail) = log
        .lines()
        .find(|line| line.contains("Can't locate PAR.pm in @INC"))
    {
        return vec![Diagnostic {
            correction: None,
            provider: Some("Biber".into()),
            severity: DiagnosticSeverity::Error,
            source: DiagnosticSource::Global,
            location: None,
            message:
                "Biber could not load its runtime. Clear Biber cache under Settings → TeX tools."
                    .into(),
            details: vec![detail.to_owned()],
        }];
    }
    if log.contains("This is Biber")
        || log.contains("Running external tool biber")
        || log.lines().any(|line| biblatex::mismatch(line).is_some())
    {
        bibliography_diagnostics(log)
    } else {
        Vec::new()
    }
}

fn describe_biber_mismatch(error: &mut Diagnostic, log: &str) {
    let mut executable = "a compatible Biber executable";
    if let Some((biber, biblatex)) = log.lines().find_map(|line| {
        let versions = line.trim().strip_prefix("This means that your biber (")?;
        let (biber, version) = versions.split_once(") and biblatex (")?;
        let (biblatex, _) = version.split_once(')')?;
        Some((biber, biblatex))
    }) {
        error.details.push(std::mem::take(&mut error.message));
        error.message = format!("Biber {biber} and BibLaTeX {biblatex} are incompatible.");
        if biblatex == "3.17" {
            executable = "Biber 2.17";
        }
    }
    error.message.push_str(&format!(
        " Choose {executable} under Settings → TeX tools → Biber options."
    ));
}

/// Tectonic's status layer emits `warning: file.tex:line: message`. Preserve
/// unfamiliar TeX chatter in the expandable raw output, not as phantom errors.
fn diagnostics(raw: &str, entry: &Path, source: &str) -> DiagnosticReport {
    let mut diagnostics = Vec::new();
    for line in raw.lines() {
        let line = line.trim();
        let (severity, message) = if let Some(m) = line.strip_prefix("error: ") {
            (DiagnosticSeverity::Error, m)
        } else if let Some(m) = line.strip_prefix("warning: ") {
            (DiagnosticSeverity::Warning, m)
        } else if line.contains(".tex:") {
            (DiagnosticSeverity::Error, line)
        } else if line.starts_with("LaTeX Warning:")
            || line.starts_with("Overfull ")
            || line.starts_with("Underfull ")
        {
            (DiagnosticSeverity::Warning, line)
        } else {
            continue;
        };
        let mut location = None;
        let mut origin = DiagnosticSource::Global;
        let mut headline = message;
        // Split from the right-hand numeric component, preserving drive letters.
        for (offset, _) in message.match_indices(':') {
            let rest = &message[offset + 1..];
            let Some((number, text)) = rest.split_once(':') else {
                continue;
            };
            let Ok(line) = number.trim().parse::<usize>() else {
                continue;
            };
            let path = Path::new(message[..offset].trim());
            if path.extension().is_none() {
                continue;
            }
            origin = if path == entry || path == Path::new(entry.file_name().unwrap()) {
                DiagnosticSource::Main
            } else {
                DiagnosticSource::File(path.into())
            };
            location = Some(DiagnosticLocation {
                line: line.max(1),
                column: 1,
            });
            headline = text.trim();
            break;
        }
        diagnostics.push(Diagnostic {
            correction: None,
            provider: Some("Tectonic".into()),
            severity,
            source: origin,
            location,
            message: headline.into(),
            details: Vec::new(),
        });
    }
    // A fatal TeX error often has `l.12` on a later log line.
    if let Some(line) = raw.lines().find_map(|s| {
        s.trim()
            .strip_prefix("l.")
            .and_then(|s| s.split_whitespace().next())
            .and_then(|s| s.parse::<usize>().ok())
    }) && line > 0
        && line <= source.lines().count()
        && let Some(error) = diagnostics
            .iter_mut()
            .find(|d| d.severity == DiagnosticSeverity::Error && d.location.is_none())
    {
        error.source = DiagnosticSource::Main;
        error.location = Some(DiagnosticLocation { line, column: 1 });
    }
    if diagnostics.iter().any(|d| {
        d.severity == DiagnosticSeverity::Error
            && d.location.is_some()
            && !wrapper_error(&d.message)
    }) {
        let mut context = Vec::new();
        diagnostics.retain(|d| {
            if wrapper_error(&d.message) {
                context.push(d.message.clone());
                false
            } else {
                true
            }
        });
        if let Some(error) = diagnostics
            .iter_mut()
            .find(|d| d.severity == DiagnosticSeverity::Error)
        {
            error.details.extend(context);
        }
    }
    crate::diagnostics::normalize_diagnostics(&mut diagnostics);
    DiagnosticReport {
        raw: raw.into(),
        diagnostics,
    }
}

fn wrapper_error(message: &str) -> bool {
    message.starts_with("something bad happened inside ")
        || message == "the XeTeX engine had an unrecoverable error"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_engine_passes_are_finite_and_driver_owned_graphs_never_rerun() {
        use crate::tex::{settings::TexSettings, tools::TexTools};
        let settings = TexSettings::default();
        let tectonic = TexOptions::configured(&settings, &TexTools::resolve(&settings));
        let mut execution = Execution::Direct(DirectPass::First);
        assert!(execution.needs_rerun_check());
        assert_eq!(execution.next_pass(""), Some(DirectPass::Second));
        execution = Execution::Direct(DirectPass::Second);
        assert_eq!(execution.next_pass(""), None);
        for log in [
            "Rerun to get cross-references right",
            "Label(s) may have changed",
        ] {
            assert_eq!(execution.next_pass(log), Some(DirectPass::Final));
            for terminal in [
                Execution::Direct(DirectPass::Final),
                Execution::Tectonic(Box::new(TectonicAttempt {
                    recipe: BiberRetry {
                        options: tectonic.clone(),
                        biber: None,
                    },
                    pass: TectonicPass::Converging,
                    biber_job: None,
                })),
                Execution::Latexmk(None),
            ] {
                assert!(!terminal.needs_rerun_check());
                assert_eq!(terminal.next_pass(log), None);
            }
        }
    }
    #[cfg(unix)]
    #[test]
    fn replacing_a_build_cancels_and_cleans_outputs_with_dotted_entry_names() {
        use std::os::unix::fs::PermissionsExt;
        let project = tempfile::tempdir().unwrap();
        let executable = project.path().join("fake-tectonic");
        fs::write(
            &executable,
            r#"#!/bin/sh
previous=''
for argument in "$@"; do
    if [ "$previous" = '--outdir' ]; then output="$argument"; fi
    case "$argument" in *.tex) entry="$argument" ;; esac
    previous="$argument"
done
if /usr/bin/grep -q WAIT "$entry"; then exec /bin/sleep 30; fi
name="${entry##*/}"
printf '%%PDF-1.7\nfixture' > "$output/${name%.tex}.pdf"
printf 'warning: main.draft.tex:1: fixture warning\n'
"#,
        )
        .unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
        let options = TexOptions {
            magic: None,
            engine: crate::tex::settings::BuildEngine::Tectonic,
            command: crate::tool_command::CommandCustomization::for_tool(
                crate::toolchain::ToolKind::Tectonic,
            )
            .into(),
            executable,
            only_cached: true,
            synctex: true,
            show_underfull_box_warnings: false,
            system: None,
        };
        let mut request = CompileRequest {
            revision: 1,
            input: super::super::CompileInput {
                language: tiptoptyp_core::document::TypesettingLanguage::Tex,
                source: "WAIT".into(),
                source_dir: project.path().into(),
                project_root: project.path().into(),
                display_name: "main.draft.tex".into(),
            },
            engine: super::super::EngineConfig::Tex(options.clone()),
        };
        let mut backend = Backend::new();
        backend.submit(&request, &options).unwrap();
        assert!(matches!(backend.state, BuildState::Admitted(_)));
        let admitted = backend.poll(|| true);
        assert!(matches!(
            admitted.as_slice(),
            [
                EngineResult {
                    event: EngineEvent::TexResolved(_),
                    ..
                },
                EngineResult {
                    event: EngineEvent::Started,
                    ..
                }
            ]
        ));
        assert!(matches!(backend.state, BuildState::Running(_)));
        assert!(
            backend.poll(|| true).is_empty(),
            "admission is emitted only once while the child waits"
        );
        let old = backend.session_mut().unwrap();
        let old_pid = old.child.child_mut().id();
        let old_directory = old.mirror.session_dir().to_owned();
        request.revision = 2;
        request.input.source = "fresh".into();
        backend.submit(&request, &options).unwrap();
        assert!(!old_directory.exists());
        assert_eq!(
            nix::sys::signal::kill(nix::unistd::Pid::from_raw(old_pid as i32), None),
            Err(nix::errno::Errno::ESRCH)
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let pdf = loop {
            let mut completed = None;
            for result in backend.poll(|| true) {
                assert_eq!(result.revision, 2);
                match result.event {
                    EngineEvent::Pdf {
                        pdf, diagnostics, ..
                    } => {
                        assert_eq!(diagnostics.diagnostics.len(), 1);
                        completed = Some(pdf);
                    }
                    EngineEvent::Failed(report) => panic!("{}", report.raw),
                    _ => {}
                }
            }
            if let Some(pdf) = completed {
                break pdf;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        };
        drop(backend);
        assert!(pdf.starts_with(b"%PDF-1.7"));
        assert_eq!(
            fs::read_dir(project.path().join(".tiptoptyp"))
                .unwrap()
                .count(),
            0
        );
        assert!(!project.path().join("main.draft.pdf").exists());
    }

    #[cfg(unix)]
    fn executable(root: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = root.join(name);
        fs::write(&path, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }
    #[cfg(unix)]
    fn system_options(root: &Path, driver: PathBuf) -> TexOptions {
        use crate::tex::{
            settings::BuildEngine,
            tools::{SystemBuildOptions, SystemProgram},
        };
        TexOptions {
            magic: None,
            engine: BuildEngine::PdfLatex,
            command: Default::default(),
            executable: root.join("fake engine"),
            only_cached: false,
            synctex: true,
            show_underfull_box_warnings: false,
            system: Some(Box::new(SystemBuildOptions {
                driver: crate::tex::settings::BuildDriver::Latexmk,
                bibliography_enabled: true,
                latexmk: Some(SystemProgram {
                    program: driver,
                    arguments: "-quiet -bibtex-cond".into(),
                }),
                bibtex: SystemProgram {
                    program: root.join("fake bibtex"),
                    arguments: "-terse".into(),
                },
                biber: SystemProgram {
                    program: root.join("fake biber"),
                    arguments: "--sortlocale en_GB".into(),
                },
            })),
        }
    }
    #[cfg(unix)]
    fn system_request(root: &Path, options: &TexOptions, source: &str) -> CompileRequest {
        CompileRequest {
            revision: 8,
            input: super::super::CompileInput {
                language: tiptoptyp_core::document::TypesettingLanguage::Tex,
                source: source.into(),
                source_dir: root.into(),
                project_root: root.into(),
                display_name: "main.draft.tex".into(),
            },
            engine: super::super::EngineConfig::Tex(options.clone()),
        }
    }
    #[cfg(unix)]
    fn finish(backend: &mut Backend) -> (Arc<[u8]>, DiagnosticReport) {
        finish_build(backend)
            .unwrap_or_else(|report| panic!("{}\n{:?}", report.raw, report.diagnostics))
    }
    #[cfg(unix)]
    fn finish_build(
        backend: &mut Backend,
    ) -> Result<(Arc<[u8]>, DiagnosticReport), DiagnosticReport> {
        finish_event(backend).map(|(pdf, report, _)| (pdf, report))
    }
    #[cfg(unix)]
    type FinishedPdf = (
        Arc<[u8]>,
        DiagnosticReport,
        Option<Arc<crate::synctex::Artifact>>,
    );
    #[cfg(unix)]
    fn finish_event(backend: &mut Backend) -> Result<FinishedPdf, DiagnosticReport> {
        let engine = backend.session().unwrap().engine;
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            for result in backend.poll(|| true) {
                match result.event {
                    EngineEvent::Pdf {
                        pdf,
                        diagnostics,
                        synctex,
                        ..
                    } => return Ok((pdf, diagnostics, synctex)),
                    EngineEvent::Failed(report) => return Err(report),
                    EngineEvent::TexResolved(info) => assert_eq!(info.engine, engine),
                    _ => {}
                }
            }
            assert!(Instant::now() < deadline, "build timed out");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[cfg(unix)]
    #[test]
    fn tectonic_reuses_auxiliary_state_and_rejects_superseded_or_incomplete_builds() {
        use crate::tex::settings::BuildEngine;
        use std::cell::Cell;

        let root = tempfile::tempdir().unwrap();
        let tectonic = executable(
            root.path(),
            "tectonic",
            r#"
previous=''
for argument in "$@"; do
    if [ "$previous" = '--outdir' ]; then output="$argument"; fi
    case "$argument" in *.tex) entry="$argument" ;; esac
    previous="$argument"
done
mode=clean
if [ -f main.draft.aux ]; then mode=seeded; fi
contents=$(cat "$entry")
printf '%%PDF-1.7\n%s %s\n' "$mode" "$contents" > "$output/main.draft.pdf"
printf '%s\n' "$contents" > "$output/main.draft.aux"
if [ "$contents" != 'remove table' ]; then
    printf 'table\n' > "$output/main.draft.toc"
fi
"#,
        );
        let options = TexOptions {
            magic: None,
            engine: BuildEngine::Tectonic,
            command: crate::tool_command::CommandCustomization::for_tool(
                crate::toolchain::ToolKind::Tectonic,
            )
            .into(),
            executable: tectonic,
            only_cached: true,
            synctex: false,
            show_underfull_box_warnings: false,
            system: None,
        };
        let submit = |backend: &mut Backend, source| {
            backend
                .submit(&system_request(root.path(), &options, source), &options)
                .unwrap();
        };
        let mut backend = Backend::new();
        submit(&mut backend, "original");
        assert!(finish(&mut backend).0.ends_with(b"clean original\n"));
        submit(&mut backend, "edited");
        assert!(finish(&mut backend).0.ends_with(b"seeded edited\n"));

        submit(&mut backend, "obsolete");
        assert_eq!(backend.poll(|| true).len(), 2);
        assert!(
            backend
                .session_mut()
                .unwrap()
                .child
                .child_mut()
                .wait()
                .unwrap()
                .success()
        );
        let checks = Cell::new(0);
        assert!(
            backend
                .poll(|| {
                    checks.set(checks.get() + 1);
                    checks.get() < 3
                })
                .is_empty()
        );
        assert!(!backend.is_running());

        submit(&mut backend, "remove table");
        let mirror = backend.session().unwrap().mirror.path().parent().unwrap();
        assert_eq!(
            fs::read(mirror.join("main.draft.aux")).unwrap(),
            b"edited\n"
        );
        assert!(mirror.join("main.draft.toc").is_file());
        let (pdf, report) = finish(&mut backend);
        assert!(pdf.ends_with(b"clean remove table\n"));
        assert!(report.raw.contains("Running a clean build"), "{report:?}");
        assert!(!root.path().join("main.draft.aux").exists());

        // A project-owned relative input wins over a cached file.
        let local_aux = root.path().join("main.draft.aux");
        fs::write(&local_aux, "project owned\n").unwrap();
        submit(&mut backend, "local input");
        let session = backend.session().unwrap();
        assert!(
            matches!(&session.execution, Execution::Tectonic(attempt) if matches!(attempt.pass, TectonicPass::Converging))
        );
        finish(&mut backend);
        assert_eq!(fs::read_to_string(local_aux).unwrap(), "project owned\n");
    }

    #[cfg(unix)]
    #[test]
    fn latexmk_build_is_finite_uses_overlay_and_never_publishes_to_project() {
        let project = tempfile::tempdir().unwrap();
        fs::write(project.path().join("main.draft.tex"), "saved source").unwrap();
        fs::write(project.path().join("library.bib"), "bibliography").unwrap();
        fs::write(project.path().join("main.draft.pdf"), "original PDF").unwrap();
        let driver = executable(
            project.path(),
            "fake latexmk",
            r#"
output=''
for argument in "$@"; do
  case "$argument" in
    -pvc) exit 10 ;;
    -outdir=*) output=${argument#-outdir=} ;;
    *.tex) entry=$argument ;;
  esac
done
[ "$(cat "$entry")" = 'unsaved source' ]
[ "$(cat library.bib)" = bibliography ]
printf '%%PDF-1.7\n' > "$output/main.draft.pdf"
printf '%s\n' "$@" > "$output/args"
printf '%s:1: fixture failure should map to original source\n' "$entry"
"#,
        );
        let options = system_options(project.path(), driver);
        let request = system_request(project.path(), &options, "unsaved source");
        let mut backend = Backend::new();
        backend.submit(&request, &options).unwrap();
        let session = backend.session().unwrap();
        assert!(
            matches!(session.execution, Execution::Latexmk(_)),
            "latexmk reruns are not repeated by the adapter"
        );
        let private = session.mirror.session_dir().to_owned();
        let (pdf, diagnostics) = finish(&mut backend);
        assert!(pdf.starts_with(b"%PDF-"));
        assert_eq!(diagnostics.diagnostics[0].source, DiagnosticSource::Main);
        assert!(!private.exists());
        assert_eq!(
            fs::read_to_string(project.path().join("main.draft.tex")).unwrap(),
            "saved source"
        );
        assert_eq!(
            fs::read_to_string(project.path().join("main.draft.pdf")).unwrap(),
            "original PDF"
        );
        assert!(!project.path().join("main.draft.aux").exists());
    }
    #[cfg(unix)]
    #[test]
    fn latexmk_arguments_preserve_literal_tools_and_forbid_watch_modes() {
        use crate::tex::settings::BuildEngine;
        let root = tempfile::tempdir().unwrap();
        let options = system_options(root.path(), root.path().join("latexmk"));
        for (engine, mode) in [
            (BuildEngine::PdfLatex, "-pdf"),
            (BuildEngine::XeLatex, "-pdfxe"),
            (BuildEngine::LuaLatex, "-pdflua"),
        ] {
            let mut options = options.clone();
            options.engine = engine;
            let command = latexmk_command(
                &options,
                &root.path().join("main.tex"),
                &root.path().join("output"),
            )
            .unwrap();
            let args = command
                .get_args()
                .map(|s| s.to_str().unwrap())
                .collect::<Vec<_>>();
            for required in [mode, "-norc", "-pvc-", "-pv-", "-view=none"] {
                assert!(args.contains(&required), "{args:?}");
            }
            let code = args[args.iter().position(|a| *a == "-e").unwrap() + 1];
            assert!(code.contains("$biber = ") && code.contains("$bibtex = "));
            assert!(code.contains("-no-shell-escape") && code.contains("%O %S"));
            assert!(!args.contains(&"-pvc"));
        }
        let mut options = options;
        options
            .system
            .as_mut()
            .unwrap()
            .latexmk
            .as_mut()
            .unwrap()
            .arguments = "--pvc".into();
        assert!(latexmk_command(&options, &root.path().join("main.tex"), root.path()).is_err());
        options.system.as_mut().unwrap().latexmk = None;
        assert!(
            latexmk_command(&options, &root.path().join("main.tex"), root.path())
                .unwrap_err()
                .to_string()
                .contains("Install latexmk")
        );
        assert_eq!(
            literal_tool_command(Path::new("/tmp/tool"), "'literal %S' '$(touch nope)'").unwrap(),
            "/tmp/tool 'literal %%S' '$(touch nope)'"
        );
    }
    #[cfg(unix)]
    #[test]
    fn replacing_latexmk_build_cancels_entire_group_and_private_workspace() {
        let project = tempfile::tempdir().unwrap();
        let driver = executable(project.path(), "waiting latexmk", "exec /bin/sleep 30");
        let options = system_options(project.path(), driver);
        let mut backend = Backend::new();
        backend
            .submit(&system_request(project.path(), &options, "first"), &options)
            .unwrap();
        let session = backend.session().unwrap();
        let private = session.mirror.session_dir().to_owned();
        let pid = backend.session_mut().unwrap().child.child_mut().id();
        let mut invalid = options.clone();
        invalid.system.as_mut().unwrap().latexmk = None;
        assert!(
            backend
                .submit(
                    &system_request(project.path(), &invalid, "second"),
                    &invalid
                )
                .is_err()
        );
        assert!(!private.exists());
        assert_eq!(
            nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid as i32), None),
            Err(nix::errno::Errno::ESRCH)
        );
        assert!(!backend.is_running());
    }
    #[cfg(unix)]
    #[test]
    fn tectonic_remembers_bibliography_recovery_for_each_open_document() {
        use crate::compiler::{Backend as ActiveBackend, Backends, TexCompileDocument};
        use crate::tex::{
            settings::{BuildEngine, TexSettings},
            tools::TexTools,
        };
        let root = tempfile::tempdir().unwrap();
        let texlive = root.path().join("texlive");
        let bin = texlive.join("bin/test-target");
        let package = texlive.join("texmf-dist/tex/latex/biblatex");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(package.join("bbx")).unwrap();
        fs::write(
            package.join("biblatex.sty"),
            "\\def\\abx@version{3.20}\n\\def\\blx@bcfversion{3.11}\n",
        )
        .unwrap();
        fs::write(package.join("bbx/standard.bbx"), "installed style").unwrap();
        fs::write(root.path().join("standard.bbx"), "project style").unwrap();
        let biber = executable(&bin, "biber", "printf 'INFO - This is Biber 2.20\\n'");
        let tectonic = executable(
            root.path(),
            "tectonic",
            r#"
if [ -f cold-biber ]; then
  fail_biber() {
    printf 'error: the external tool exited with an error code\n'
    printf "Can't locate PAR.pm in @INC\n"
    exit 2
  }
  case "${PAR_GLOBAL_TMPDIR:-}" in
    */.tiptoptyp/biber-cache-*)
      test -d "$PAR_GLOBAL_TMPDIR" || exit 4
      test ! -f "$PAR_GLOBAL_TMPDIR/broken" || fail_biber
      ;;
    *) fail_biber ;;
  esac
fi
biber
if [ -f biblatex.sty ] && grep -q '3.20' biblatex.sty; then
  [ "$(cat standard.bbx)" = 'project style' ] || exit 3
  while [ "$1" != --outdir ]; do shift; done
  printf '%%PDF-1.7\n' > "$2/main.draft.pdf"
else
  printf 'error: the external tool exited with an error code\n'
  printf 'ERROR - Error: Found biblatex control file version 3.8, expected version 3.11.\n'
  printf 'This means that your biber (2.20) and biblatex (3.17) versions are incompatible.\n'
  exit 2
fi
"#,
        );
        let latexmk = executable(root.path(), "latexmk", "exit 99");
        let settings = TexSettings::default();
        let mut tools = TexTools::resolve(&settings);
        tools.set_distribution_for_test(BuildEngine::Tectonic, tectonic);
        tools.set_distribution_for_test(BuildEngine::XeLatex, latexmk.clone());
        tools.latexmk = Some(latexmk);
        tools.biber = Some(biber);
        let mut options = TexOptions::configured(&settings, &tools);
        options.magic = Some(Arc::new(magic::MagicContext {
            settings,
            tools,
            overlays: Vec::new(),
        }));
        let mut backend = Backend::new();
        let source = "% !BIB program = biber\n";
        for first_build in [true, false] {
            backend
                .submit(&system_request(root.path(), &options, source), &options)
                .unwrap();
            let (_, report) = finish(&mut backend);
            assert_eq!(
                report.raw.contains("Retrying Tectonic with BibLaTeX 3.20"),
                first_build
            );
            assert!(report.diagnostics.is_empty(), "{report:?}");
        }
        assert!(!root.path().join("biblatex.sty").exists());
        let mut backends = Backends::default();
        let cold_biber = root.path().join("cold-biber");
        fs::write(&cold_biber, "require isolated cache").unwrap();
        let first = Arc::new(TexCompileDocument {
            requests: Default::default(),
        });
        let second = Arc::new(TexCompileDocument {
            requests: Default::default(),
        });
        let build = |backends: &mut Backends, document: &Arc<TexCompileDocument>, revision| {
            let mut request = system_request(root.path(), &options, source);
            request.revision = revision;
            backends
                .submit(&request, Some(Arc::downgrade(document)))
                .unwrap();
            let Some(ActiveBackend::Tex { compiler, .. }) = &mut backends.active else {
                panic!("Tectonic compiler should own the request");
            };
            let (_, report) = finish(compiler);
            let cache = compiler.retained.as_ref().unwrap().cache.as_ref().unwrap();
            assert!(report.diagnostics.is_empty(), "{report:?}");
            (report, cache.directory.path().to_owned())
        };
        let (report, first_cache) = build(&mut backends, &first, 1);
        assert!(
            report
                .raw
                .contains("Retrying with a fresh extraction cache")
        );
        assert!(report.raw.contains("Retrying Tectonic with BibLaTeX 3.20"));
        backends.retire_active();
        assert!(backends.active.is_none() && first_cache.is_dir());
        let (report, second_cache) = build(&mut backends, &second, 2);
        assert!(report.raw.contains("Retrying Tectonic with BibLaTeX 3.20"));
        assert_ne!(first_cache, second_cache);
        drop(second);
        backends.collect_closed_tex();
        assert!(first_cache.is_dir());
        assert!(!second_cache.exists());

        let (report, warmed_cache) = build(&mut backends, &first, 3);
        assert!(!report.raw.contains("Build retry"), "{report:?}");
        assert_eq!(warmed_cache, first_cache);
        fs::write(first_cache.join("broken"), "simulate an interrupted cache").unwrap();
        let (report, repaired_cache) = build(&mut backends, &first, 4);
        assert!(
            report
                .raw
                .contains("Retrying with a fresh extraction cache")
        );
        assert!(!report.raw.contains("Retrying Tectonic with BibLaTeX"));
        assert_ne!(repaired_cache, first_cache);
        assert!(!first_cache.exists());
        let program = options
            .magic
            .as_ref()
            .unwrap()
            .tools
            .biber
            .as_ref()
            .unwrap();
        let mut biber = fs::read_to_string(program).unwrap();
        biber.push_str("\n# replaced while the document is open\n");
        fs::write(program, biber).unwrap();
        let (report, replaced_cache) = build(&mut backends, &first, 5);
        assert!(report.raw.contains("Retrying Tectonic with BibLaTeX 3.20"));
        assert_ne!(replaced_cache, repaired_cache);
        assert!(!repaired_cache.exists());
        backends.retire_active();
        drop(first);
        backends.collect_closed_tex();
        assert!(!replaced_cache.exists());
        fs::remove_file(cold_biber).unwrap();
        let mut custom_bundle = options.clone();
        Arc::make_mut(&mut custom_bundle.command)
            .arguments
            .push_str(" --bundle custom.ttb");
        backend
            .submit(
                &system_request(root.path(), &custom_bundle, source),
                &custom_bundle,
            )
            .unwrap();
        let report = finish_build(&mut backend).unwrap_err();
        assert!(
            report.diagnostics.iter().any(|d| {
                d.provider.as_deref() == Some("Biber")
                    && d.message
                        .contains("Biber 2.20 and BibLaTeX 3.17 are incompatible")
                    && d.message.contains("Choose Biber 2.17")
                    && d.details.iter().any(|detail| {
                        detail.contains("control file version 3.8, expected version 3.11")
                    })
            }),
            "{report:?}"
        );
        assert!(!report.raw.contains("Retrying Tectonic"));
        fs::write(root.path().join("biblatex.sty"), "project's biblatex").unwrap();
        backend
            .submit(&system_request(root.path(), &options, source), &options)
            .unwrap();
        assert!(finish_build(&mut backend).is_err());
        assert_eq!(
            fs::read_to_string(root.path().join("biblatex.sty")).unwrap(),
            "project's biblatex"
        );
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "requires cached Tectonic, TeX Live with Biber and pdftotext"]
    fn installed_tectonic_builds_the_biber_fixture() {
        use crate::tex::{settings::TexSettings, tools::TexTools};
        let root = tempfile::tempdir().unwrap();
        let source = include_str!("../../tests/fixtures/tex-biber/main.tex");
        let bibliography = include_str!("../../tests/fixtures/tex-biber/library.bib");
        fs::write(root.path().join("main.draft.tex"), source).unwrap();
        let library = root.path().join("library.bib");
        let entries = format!(
            "{bibliography}\n@book{{babbage, author={{Charles Babbage}}, title={{Difference Engine}}, year={{1822}}}}\n",
        );
        fs::write(&library, &entries).unwrap();
        let settings = TexSettings {
            only_cached: true,
            ..TexSettings::default()
        };
        let tools = TexTools::resolve(&settings);
        let mut options = TexOptions::configured(&settings, &tools);
        options.magic = Some(Arc::new(magic::MagicContext {
            settings,
            tools,
            overlays: Vec::new(),
        }));
        let mut backend = Backend::new();
        let verification_pdf = root.path().join("verification.pdf");
        let build =
            |backend: &mut Backend, source, speculative, bibliography_reused, replayed_preamble| {
                backend
                    .submit(&system_request(root.path(), &options, source), &options)
                    .unwrap();
                assert_eq!(
                    matches!(
                        &backend.session().unwrap().execution,
                        Execution::Tectonic(attempt)
                            if matches!(attempt.pass, TectonicPass::VerifyingBibliography { .. })
                    ),
                    speculative
                );
                let (pdf, report, synctex) =
                    finish_event(backend).unwrap_or_else(|report| panic!("{report:?}"));
                assert_eq!(
                    report
                        .raw
                        .contains("Reused output from identical bibliography inputs"),
                    bibliography_reused,
                    "{report:?}"
                );
                assert_eq!(
                    report.raw.contains("Restored the compiled LaTeX preamble"),
                    replayed_preamble,
                    "{report:?}"
                );
                assert!(report.raw.to_ascii_lowercase().contains("biber"));
                assert!(report.diagnostics.is_empty(), "{report:?}");
                fs::write(&verification_pdf, &pdf).unwrap();
                let extract = |arguments: &[&str]| {
                    let text = Command::new("pdftotext")
                        .args(arguments)
                        .arg(&verification_pdf)
                        .arg("-")
                        .output()
                        .unwrap();
                    assert!(text.status.success());
                    String::from_utf8(text.stdout).unwrap()
                };
                (
                    extract(&[]),
                    extract(&["-bbox-layout"]),
                    pdf,
                    synctex.unwrap(),
                )
            };
        let references = source
            .replace("% !BIB program = biber", "% verified source header")
            .replace(
                "\\usepackage[backend",
                "\\usepackage[margin=1in]{geometry}\n\\usepackage[backend",
            )
            .replace(
                r"\printbibliography",
                concat!(
                    "\\newread\\selfinput\\openin\\selfinput=\\jobname.tex\n",
                    "\\begingroup\\endlinechar=-1\\global\\readline\\selfinput to \\sourceheader\\endgroup\n",
                    "\\closein\\selfinput\n",
                    "\\par\\sourceheader\\par\n",
                    "\\section{Start}\\label{sec:anchor} Section~\\ref{sec:anchor}. \\printbibliography",
                ),
            );
        let (text, full_layout, full_pdf, full_synctex) =
            build(&mut backend, &references, false, false, false);
        assert!(
            text.contains("Ada Lovelace")
                && text.contains("Analytical Engine")
                && text.contains("verified source header"),
            "{text}"
        );
        assert!(text.contains("Section 1."), "{text}");
        assert!(backend.is_preparing_preamble());
        let deadline = Instant::now() + Duration::from_secs(20);
        while backend.is_preparing_preamble() {
            assert!(Instant::now() < deadline, "preamble preparation timed out");
            std::thread::sleep(Duration::from_millis(10));
            backend.poll_preamble();
        }

        let (reused_text, reused_layout, reused_pdf, reused_synctex) =
            build(&mut backend, &references, true, true, true);
        assert_eq!(reused_text, text);
        // Compare real PDF page and word geometry, excluding document metadata.
        let (_, full_pages) = full_layout.split_once("<doc>").unwrap();
        let (_, reused_pages) = reused_layout.split_once("<doc>").unwrap();
        assert_eq!(reused_pages, full_pages);
        let citation_line = references[..references.find("Citation~").unwrap()]
            .lines()
            .count()
            + 1;
        let sync = |artifact: &crate::synctex::Artifact, pdf: &[u8]| {
            crate::synctex::query(
                artifact,
                pdf,
                crate::synctex::Query::Source {
                    path: root.path().join("main.draft.tex"),
                    line: citation_line,
                    column: 1,
                },
            )
            .unwrap()
        };
        assert_eq!(
            sync(&reused_synctex, &reused_pdf),
            sync(&full_synctex, &full_pdf)
        );

        let prose = references.replace("Citation~", "Reference~");
        let (text, _, _, _) = build(&mut backend, &prose, true, true, true);
        assert!(
            text.contains("Reference") && text.contains("Ada Lovelace"),
            "{text}"
        );

        let numbered = references.replace(r"\section{Start}", r"\section{Earlier}\section{Start}");
        let (text, _, _, _) = build(&mut backend, &numbered, true, true, false);
        assert!(text.contains("Section 2."), "{text}");
        assert!(text.contains("Ada Lovelace"), "{text}");

        let updated = entries.replace("Analytical Engine", "Numerical Formula");
        assert_eq!(updated.len(), entries.len());
        fs::write(&library, &updated).unwrap();
        let (text, _, _, _) = build(&mut backend, &numbered, false, false, false);
        assert!(text.contains("Numerical Formula"), "{text}");
        let cited = numbered.replace(r"\cite{lovelace}", r"\cite{babbage}");
        let (text, _, _, _) = build(&mut backend, &cited, true, false, false);
        assert!(
            text.contains("Charles Babbage") && !text.contains("Ada Lovelace"),
            "{text}"
        );
        assert_eq!(fs::read_to_string(&library).unwrap(), updated);
        assert!(!root.path().join("main.draft.bbl").exists());
    }

    #[cfg(unix)]
    #[test]
    fn latexmk_retries_interrupted_biber_in_a_private_cache() {
        let root = tempfile::tempdir().unwrap();
        let driver = executable(
            root.path(),
            "fake latexmk",
            r#"
for argument in "$@"; do
  case "$argument" in -outdir=*) output=$(printf '%s' "$argument" | cut -c9-) ;; esac
done
case "${PAR_GLOBAL_TMPDIR:-}" in
  */biber-cache-*)
    test -d "$PAR_GLOBAL_TMPDIR" || exit 3
    printf '%%PDF-1.7\n' > "$output/main.draft.pdf"
    ;;
  *)
    printf "Rc files read:\nLatexmk: Error return from 'biber main.draft'\n"
    printf 'INFO - This is Biber 2.20\nINFO - Found BibTeX data source\n' > "$output/main.draft.blg"
    exit 12
    ;;
esac
"#,
        );
        let options = system_options(root.path(), driver);
        let mut backend = Backend::new();
        backend
            .submit(&system_request(root.path(), &options, "source"), &options)
            .unwrap();
        let (_, report) = finish(&mut backend);
        assert!(
            report
                .raw
                .contains("Retrying with a fresh extraction cache")
        );
        assert!(report.raw.contains("Rc files read:"));
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "requires a local TeX distribution with latexmk, BibTeX and Biber"]
    fn installed_latexmk_builds_bibtex_and_biber_without_changing_sources() {
        use crate::tex::{
            settings::{BuildEngine, TexSettings},
            tools::TexTools,
        };
        for engine in [
            BuildEngine::PdfLatex,
            BuildEngine::XeLatex,
            BuildEngine::LuaLatex,
        ] {
            for biber in [false, true] {
                let project = tempfile::tempdir().unwrap();
                let bibliography = "@book{fixture, author={Ada Lovelace}, title={Analytical Engine}, year={1843}, publisher={Example}}\n";
                fs::write(project.path().join("library.bib"), bibliography).unwrap();
                let source = if biber {
                    "\\documentclass{article}\n\\usepackage[backend=biber]{biblatex}\n\\addbibresource{library.bib}\n\\begin{document}\nCitation~\\cite{fixture}.\n\\printbibliography\n\\end{document}\n"
                } else {
                    "\\documentclass{article}\n\\begin{document}\nCitation~\\cite{fixture}.\n\\bibliographystyle{plain}\n\\bibliography{library}\n\\end{document}\n"
                };
                let settings = TexSettings {
                    build_engine: engine,
                    ..Default::default()
                };
                let tools = TexTools::resolve(&settings);
                let options = TexOptions {
                    magic: None,
                    engine,
                    command: Default::default(),
                    executable: tools.distribution(engine).expect("installed engine").into(),
                    only_cached: true,
                    synctex: true,
                    show_underfull_box_warnings: false,
                    system: tools.build_options(&settings),
                };
                let mut backend = Backend::new();
                backend
                    .submit(&system_request(project.path(), &options, source), &options)
                    .unwrap();
                // latexmk logs every pass, including expected first-pass
                // undefined citations. Inspect the final engine log and bbl
                // before the backend snapshots output and retires its mirror.
                let deadline = Instant::now() + Duration::from_secs(60);
                let final_output = loop {
                    let session = backend.session_mut().unwrap();
                    if session.child.try_wait().unwrap().is_some() {
                        break session.pdf.clone();
                    }
                    assert!(
                        Instant::now() < deadline,
                        "{} / biber={biber} timed out",
                        engine.label()
                    );
                    std::thread::sleep(Duration::from_millis(20));
                };
                let final_log = fs::read_to_string(final_output.with_extension("log")).unwrap();
                assert!(
                    !final_log.contains("undefined citations")
                        && !final_log.contains("Citation `fixture'"),
                    "{} / biber={biber}: {final_log}",
                    engine.label()
                );
                let bbl = fs::read_to_string(final_output.with_extension("bbl")).unwrap();
                assert!(
                    bbl.contains("Lovelace"),
                    "{} / biber={biber}: {bbl}",
                    engine.label()
                );
                let (pdf, diagnostics) = finish(&mut backend);
                assert!(pdf.starts_with(b"%PDF-"));
                assert!(
                    diagnostics
                        .raw
                        .contains(if biber { "biber" } else { "bibtex" })
                );
                assert_eq!(
                    fs::read_to_string(project.path().join("library.bib")).unwrap(),
                    bibliography
                );
                assert!(!project.path().join("main.draft.pdf").exists());
                assert!(!project.path().join("main.draft.aux").exists());
                assert!(!project.path().join("main.draft.bbl").exists());
                assert!(
                    fs::read_dir(project.path().join(".tiptoptyp"))
                        .unwrap()
                        .next()
                        .is_none()
                );
            }
        }
    }

    #[test]
    fn external_tool_failures_show_the_cause_instead_of_empty_stream_headers() {
        for (stdout, stderr, provider, cause) in [
            (
                "",
                "usage: lipo\n/Library/TeX/texbin/biber: extracting arm64 binary with lipo failed (wstatus=256)",
                "Biber",
                "lipo",
            ),
            (
                "INFO - This is Biber 2.20\nERROR - Cannot find library.bib",
                "",
                "Biber",
                "Cannot find library.bib",
            ),
            ("", "font helper failed", "Tectonic", "font helper failed"),
            ("loader failure", "", "Tectonic", "loader failure"),
            ("", "", "Tectonic", "code 255"),
        ] {
            let log = format!(
                "warning: main.tex:2: real warning\nerror: the external tool exited with an error code; its stdout was:\n\n======\n{stdout}\n======\nerror: its stderr was:\n\n======\n{stderr}\n======\nerror: the external tool exited with error code 255\n"
            );
            let mut report = diagnostics(&log, Path::new("main.tex"), "text\ntext");
            add_tectonic_tool_diagnostics(&mut report, &log, "");
            assert_eq!(report.raw, log);
            assert_eq!(report.diagnostics.len(), 2, "{report:?}");
            let error = &report.diagnostics[0];
            assert_eq!(error.provider.as_deref(), Some(provider));
            assert!(error.message.contains(cause), "{error:?}");
            assert_eq!(report.diagnostics[1].line(), Some(2));
        }
    }

    #[test]
    fn bibliography_messages_keep_provider_and_ignore_info() {
        let diagnostics = bibliography_diagnostics(
            "[0] INFO - This is Biber 2.20\n[1] WARN - Missing field year\n[2] ERROR - Cannot find database\n",
        );
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(diagnostics[0].provider.as_deref(), Some("Biber"));
        assert_eq!(diagnostics[1].severity, DiagnosticSeverity::Error);
        let diagnostics =
            bibliography_diagnostics("This is BibTeX\nWarning--empty publisher in fixture\n");
        assert_eq!(diagnostics[0].provider.as_deref(), Some("BibTeX"));
    }
    #[cfg(unix)]
    #[test]
    fn latexmk_diagnostics_discard_resolved_first_pass_citations() {
        let project = tempfile::tempdir().unwrap();
        let driver = executable(
            project.path(),
            "fixture latexmk",
            r#"
for argument in "$@"; do
  case "$argument" in -outdir=*) output=${argument#-outdir=} ;; esac
done
printf '%%PDF-1.7\n' > "$output/main.draft.pdf"
printf 'LaTeX Warning: persistent final warning\n' > "$output/main.draft.log"
printf 'LaTeX Warning: Citation fixture undefined\n'
"#,
        );
        let options = system_options(project.path(), driver);
        let mut backend = Backend::new();
        backend
            .submit(
                &system_request(project.path(), &options, "source"),
                &options,
            )
            .unwrap();
        let (_, report) = finish(&mut backend);
        assert!(report.raw.contains("Citation fixture undefined"));
        assert_eq!(report.diagnostics.len(), 1);
        assert!(
            report.diagnostics[0]
                .message
                .contains("persistent final warning")
        );
    }

    #[cfg(unix)]
    #[test]
    fn underfull_warning_visibility_preserves_real_diagnostics_and_raw_logs_for_every_engine() {
        use crate::tex::settings::BuildEngine;
        for engine in BuildEngine::ALL {
            for show_underfull in [false, true] {
                let project = tempfile::tempdir().unwrap();
                let driver = executable(
                    project.path(),
                    "fixture compiler",
                    r#"
output=''
next_output=no
for argument in "$@"; do
  if [ "$next_output" = yes ]; then output=$argument; next_output=no; fi
  case "$argument" in
    --outdir) next_output=yes ;;
    -outdir=*) output=${argument#-outdir=} ;;
  esac
done
printf '%%PDF-1.7\n' > "$output/main.draft.pdf"
cat > "$output/main.draft.log" <<'LOG'
Underfull \hbox (badness 10000) in paragraph at lines 1--2
Underfull \vbox (badness 10000) while output is active
Overfull \hbox (12.0pt too wide) at line 2
LaTeX Warning: Reference `missing' on page 1 undefined on input line 2.
main.draft.tex:2: Undefined control sequence.
LOG
cat "$output/main.draft.log"
cat > "$output/main.draft.blg" <<'LOG'
[0] INFO - This is Biber 2.20
[1] WARN - Missing bibliography field year
[2] ERROR - Cannot find bibliography database
LOG
"#,
                );
                let mut options = system_options(project.path(), driver.clone());
                options.engine = engine;
                options.show_underfull_box_warnings = show_underfull;
                if engine == BuildEngine::Tectonic {
                    options.executable = driver;
                    options.command = crate::tool_command::CommandCustomization::for_tool(
                        crate::toolchain::ToolKind::Tectonic,
                    )
                    .into();
                    options.system = None;
                }
                let mut backend = Backend::new();
                backend
                    .submit(
                        &system_request(project.path(), &options, "first\nsecond"),
                        &options,
                    )
                    .unwrap();
                let (_, report) = finish(&mut backend);
                assert_eq!(
                    report
                        .diagnostics
                        .iter()
                        .filter(|d| d.message.starts_with("Underfull "))
                        .count(),
                    if show_underfull { 2 } else { 0 },
                    "{engine:?}"
                );
                assert!(
                    report
                        .diagnostics
                        .iter()
                        .any(|d| d.message.starts_with("Overfull ")),
                    "{engine:?}"
                );
                assert!(
                    report
                        .diagnostics
                        .iter()
                        .any(|d| d.message.contains("Reference `missing'")),
                    "{engine:?}"
                );
                assert!(
                    report
                        .diagnostics
                        .iter()
                        .any(|d| d.severity == DiagnosticSeverity::Error
                            && d.message.contains("Undefined control sequence")),
                    "{engine:?}"
                );
                assert!(report.raw.contains("Underfull \\hbox"), "{engine:?}");
                if engine != BuildEngine::Tectonic {
                    assert!(
                        report
                            .diagnostics
                            .iter()
                            .any(|d| d.provider.as_deref() == Some("Biber")
                                && d.message.contains("Missing bibliography field")),
                        "{engine:?}"
                    );
                    assert!(
                        report
                            .diagnostics
                            .iter()
                            .any(|d| d.provider.as_deref() == Some("Biber")
                                && d.severity == DiagnosticSeverity::Error),
                        "{engine:?}"
                    );
                    assert!(
                        report.raw.contains("Final TeX log")
                            && report.raw.contains("Bibliography log"),
                        "{engine:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn underfull_filter_cannot_hide_an_error_or_an_unrelated_warning() {
        for (severity, message, visible) in [
            (
                DiagnosticSeverity::Warning,
                "Underfull \\hbox (badness 10000)",
                false,
            ),
            (
                DiagnosticSeverity::Warning,
                "Underfull \\vbox (badness 10000)",
                false,
            ),
            (
                DiagnosticSeverity::Error,
                "Underfull \\hbox is an actual fixture error",
                true,
            ),
            (
                DiagnosticSeverity::Warning,
                "Overfull \\hbox (10pt too wide)",
                true,
            ),
            (
                DiagnosticSeverity::Warning,
                "LaTeX Warning: Citation missing undefined",
                true,
            ),
            (
                DiagnosticSeverity::Warning,
                "Package warning mentioning Underfull \\hbox",
                true,
            ),
        ] {
            let diagnostic = Diagnostic {
                severity,
                message: message.into(),
                ..DiagnosticReport::error("fixture".into())
                    .diagnostics
                    .remove(0)
            };
            assert_eq!(
                compiler_diagnostic_visible(&diagnostic, false),
                visible,
                "{message}"
            );
            assert!(compiler_diagnostic_visible(&diagnostic, true), "{message}");
        }
    }

    #[test]
    fn parses_status_locations_without_splitting_windows_drive() {
        let report = diagnostics(
            "warning: main.tex:2: Underfull box\nerror: C:\\work\\part.tex:9: Undefined control sequence\nl.1 \\oops\n",
            Path::new("main.tex"),
            "é😀\ntext",
        );
        assert_eq!(report.diagnostics.len(), 2);
        assert_eq!(report.diagnostics[0].source, DiagnosticSource::Main);
        assert_eq!(report.diagnostics[0].location.unwrap().line, 2);
        assert_eq!(report.diagnostics[1].location.unwrap().line, 9);
    }
    #[test]
    #[ignore = "requires a local TeX distribution and synctex"]
    fn installed_engines_build_and_synctex_round_trip_after_private_mirror_is_removed() {
        use crate::tex::settings::BuildEngine;
        for engine in [
            BuildEngine::PdfLatex,
            BuildEngine::XeLatex,
            BuildEngine::LuaLatex,
        ] {
            let executable = crate::tex::tools::distribution_tool(engine.executable())
                .expect("install TeX distribution");
            let project = tempfile::tempdir().unwrap();
            let source = "\\documentclass{article}\n\\begin{document}\n\\section{Introduction}\nA short paragraph for source navigation.\n\\end{document}\n";
            let options = TexOptions {
                magic: None,
                engine,
                executable,
                command: Default::default(),
                only_cached: true,
                synctex: true,
                show_underfull_box_warnings: false,
                system: None,
            };
            let request = CompileRequest {
                revision: 1,
                input: super::super::CompileInput {
                    language: tiptoptyp_core::document::TypesettingLanguage::Tex,
                    source: source.into(),
                    source_dir: project.path().into(),
                    project_root: project.path().into(),
                    display_name: "main.tex".into(),
                },
                engine: super::super::EngineConfig::Tex(options.clone()),
            };
            let mut backend = Backend::new();
            backend.submit(&request, &options).unwrap();
            let deadline = Instant::now() + Duration::from_secs(60);
            let (pdf, map) = loop {
                let result =
                    backend
                        .poll(|| true)
                        .into_iter()
                        .find_map(|result| match result.event {
                            EngineEvent::Pdf { pdf, synctex, .. } => {
                                Some((pdf, synctex.expect("SyncTeX map")))
                            }
                            EngineEvent::Failed(report) => {
                                panic!("{}: {}", engine.label(), report.raw)
                            }
                            _ => None,
                        });
                if let Some(result) = result {
                    break result;
                }
                assert!(Instant::now() < deadline, "{} timed out", engine.label());
                std::thread::sleep(Duration::from_millis(20));
            };
            assert!(!map.mirror.exists());
            assert!(pdf.starts_with(b"%PDF-"));
            let target = crate::synctex::query(
                &map,
                &pdf,
                crate::synctex::Query::Source {
                    path: project.path().join("main.tex"),
                    line: 4,
                    column: 1,
                },
            )
            .unwrap();
            let crate::synctex::Destination::Page { page, x, y } = target else {
                panic!("expected PDF destination")
            };
            let target =
                crate::synctex::query(&map, &pdf, crate::synctex::Query::Page { page, x, y })
                    .unwrap();
            let crate::synctex::Destination::Source { path, line, .. } = target else {
                panic!("expected source destination")
            };
            assert_eq!(
                path,
                project.path().canonicalize().unwrap().join("main.tex")
            );
            assert!((3..=4).contains(&line), "{engine:?}: line {line}");
            assert!(!project.path().join("main.pdf").exists());
        }
    }

    #[test]
    #[ignore = "builds arXiv manual fixtures with every installed engine; needs toolchains, packages and minutes"]
    fn arxiv_manual_fixtures_build_with_every_installed_engine() {
        use crate::tex::settings::BuildEngine;
        fn copy_dir(source: &Path, destination: &Path) {
            fs::create_dir_all(destination).unwrap();
            for entry in fs::read_dir(source).unwrap() {
                let entry = entry.unwrap();
                let target = destination.join(entry.file_name());
                if entry.file_type().unwrap().is_dir() {
                    copy_dir(&entry.path(), &target);
                } else {
                    fs::copy(entry.path(), target).unwrap();
                }
            }
        }
        fn entry_point(directory: &Path) -> PathBuf {
            let mut entries = fs::read_dir(directory)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .filter(|path| {
                    path.extension().is_some_and(|extension| extension == "tex")
                        && fs::read_to_string(path)
                            .is_ok_and(|source| source.contains("\\documentclass"))
                })
                .collect::<Vec<_>>();
            assert_eq!(entries.len(), 1, "one document entry per fixture");
            entries.pop().unwrap()
        }
        // An opt-in fixture run should exercise installed engines without
        // requiring every distribution. Refuse a vacuous pass if none exist.
        let engines = BuildEngine::ALL
            .into_iter()
            .filter_map(|engine| {
                let executable = if engine == BuildEngine::Tectonic {
                    let tool = crate::toolchain::resolve_tool(
                        crate::toolchain::ToolKind::Tectonic,
                        &crate::settings::ToolPreference::default(),
                    );
                    tool.is_available().then_some(tool.program)
                } else {
                    crate::tex::tools::distribution_tool(engine.executable())
                };
                executable.map(|path| (engine, path))
            })
            .collect::<Vec<_>>();
        assert!(!engines.is_empty(), "install at least one TeX build engine");
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("manual-tests/arxiv");
        for name in ["editikz", "lax-frobenius"] {
            let project = tempfile::tempdir().unwrap();
            copy_dir(&fixtures.join(name), project.path());
            let entry = entry_point(project.path());
            let source: Arc<str> = fs::read_to_string(&entry).unwrap().into();
            for (engine, executable) in &engines {
                let options = TexOptions {
                    magic: None,
                    engine: *engine,
                    executable: executable.clone(),
                    command: if *engine == crate::tex::settings::BuildEngine::Tectonic {
                        crate::tool_command::CommandCustomization::for_tool(
                            crate::toolchain::ToolKind::Tectonic,
                        )
                        .into()
                    } else {
                        Default::default()
                    },
                    only_cached: false,
                    synctex: false,
                    show_underfull_box_warnings: false,
                    system: None,
                };
                let request = CompileRequest {
                    revision: 1,
                    input: super::super::CompileInput {
                        language: tiptoptyp_core::document::TypesettingLanguage::Tex,
                        source: source.clone(),
                        source_dir: project.path().into(),
                        project_root: project.path().into(),
                        display_name: entry.file_name().unwrap().to_string_lossy().into_owned(),
                    },
                    engine: super::super::EngineConfig::Tex(options.clone()),
                };
                let mut backend = Backend::new();
                backend.submit(&request, &options).unwrap();
                let deadline = Instant::now() + Duration::from_secs(600);
                let pdf = loop {
                    let mut completed = None;
                    for result in backend.poll(|| true) {
                        match result.event {
                            EngineEvent::Pdf { pdf, .. } => completed = Some(pdf),
                            EngineEvent::Failed(report) => {
                                panic!("{name} with {}: {}", engine.label(), report.raw)
                            }
                            _ => {}
                        }
                    }
                    if let Some(pdf) = completed {
                        break pdf;
                    }
                    assert!(
                        Instant::now() < deadline,
                        "{name} with {} timed out",
                        engine.label()
                    );
                    std::thread::sleep(Duration::from_millis(50));
                };
                assert!(
                    pdf.starts_with(b"%PDF-"),
                    "{name} with {} produced no PDF",
                    engine.label()
                );
            }
        }
    }

    #[test]
    #[ignore = "executes pinned Tectonic; first run may download TeX packages"]
    fn real_tectonic_builds_unsaved_source_relative_inputs_errors_and_recovers() {
        let project = tempfile::tempdir().unwrap();
        fs::create_dir(project.path().join("sub")).unwrap();
        fs::write(project.path().join("sub/part.tex"), "Included text.").unwrap();
        fs::write(project.path().join("main.tex"), "disk sentinel").unwrap();
        let source = "\\documentclass{article}\n\\begin{document}\nHello é. \\input{sub/part}\n\\end{document}\n";
        let mut request = CompileRequest {
            revision: 1,
            input: super::super::CompileInput {
                language: tiptoptyp_core::document::TypesettingLanguage::Tex,
                source: source.into(),
                source_dir: project.path().into(),
                project_root: project.path().into(),
                display_name: "main.tex".into(),
            },
            engine: super::super::EngineConfig::Tex(TexOptions {
                magic: None,
                engine: crate::tex::settings::BuildEngine::Tectonic,
                command: crate::tool_command::CommandCustomization::for_tool(
                    crate::toolchain::ToolKind::Tectonic,
                )
                .into(),
                executable: crate::toolchain::resolve_tool(
                    crate::toolchain::ToolKind::Tectonic,
                    &crate::settings::ToolPreference::default(),
                )
                .program,
                only_cached: false,
                synctex: true,
                show_underfull_box_warnings: false,
                system: None,
            }),
        };
        let super::super::EngineConfig::Tex(options) = request.engine.clone() else {
            unreachable!()
        };
        let mut backend = Backend::new();
        for valid in [true, false, true] {
            request.revision += 1;
            request.input.source = if valid {
                source.into()
            } else {
                "\\documentclass{article}\n\\begin{document}\n\\undefinedcommand\n\\end{document}\n"
                    .into()
            };
            backend.submit(&request, &options).unwrap();
            let start = Instant::now();
            loop {
                let mut done = false;
                for event in backend.poll(|| true) {
                    assert_eq!(event.revision, request.revision);
                    match event.event {
                        EngineEvent::Pdf { pdf, synctex, .. } => {
                            assert!(valid);
                            assert!(pdf.starts_with(b"%PDF-"));
                            let map = synctex.expect("Tectonic must emit a SyncTeX map");
                            assert!(matches!(
                                crate::synctex::query(
                                    &map,
                                    &pdf,
                                    crate::synctex::Query::Source {
                                        path: project.path().join("main.tex"),
                                        line: 3,
                                        column: 1,
                                    }
                                )
                                .unwrap(),
                                crate::synctex::Destination::Page { page: 0, .. }
                            ));
                            done = true;
                        }
                        EngineEvent::Failed(report) => {
                            assert!(!valid, "{}", report.raw);
                            assert!(
                                report
                                    .diagnostics
                                    .iter()
                                    .any(|d| d.severity == DiagnosticSeverity::Error)
                            );
                            eprintln!("Tectonic failure diagnostics: {:?}", report.diagnostics);
                            done = true;
                        }
                        _ => {}
                    }
                }
                if done {
                    break;
                }
                assert!(start.elapsed() < BUILD_TIMEOUT + Duration::from_secs(1));
                std::thread::sleep(Duration::from_millis(15));
            }
        }
        drop(backend);
        assert_eq!(
            fs::read_to_string(project.path().join("main.tex")).unwrap(),
            "disk sentinel"
        );
        for extension in ["pdf", "aux", "log"] {
            assert!(
                !project
                    .path()
                    .join("main")
                    .with_extension(extension)
                    .exists()
            );
        }
        assert_eq!(
            fs::read_dir(project.path().join(".tiptoptyp"))
                .unwrap()
                .count(),
            0
        );
    }
}
