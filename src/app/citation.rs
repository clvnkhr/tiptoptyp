//! Review metadata before appending it to a bibliography or inserting a citation.
use super::*;
use crate::citation_import::bibtex::KeyPattern;
use crate::citation_import::{
    self, BibliographySnapshot, Identifier, ImportResult, LookupResult, SearchHit, Source,
};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) const SALT: &str = "tiptoptyp-citation-import";
const QUERY_FIELD: &str = "citation-query";
const DESTINATION_FIELD: &str = "citation-path";
const KEY_FIELD: &str = "citation-key";
const KEY_PATTERN_FIELD: &str = "citation-key-pattern";
const BIBTEX_FIELD: &str = "citation-bibtex";
const TEXT_INPUT: egui::EventFilter = egui::EventFilter {
    tab: false,
    horizontal_arrows: true,
    vertical_arrows: true,
    // Let the dialog decide whether Escape belongs to composition or Cancel.
    escape: true,
};

#[derive(Clone)]
struct Target {
    key: DocumentKey,
    cursor: CCursorRange,
    kind: DocumentKind,
}
struct Loaded {
    result: LookupResult,
    snapshot: Result<Option<Arc<BibliographySnapshot>>, String>,
}
type PaperResults = Arc<[SearchHit]>;

enum LookupInput {
    Online(Identifier),
    File(PathBuf),
}

enum PickerPurpose {
    Bibliography,
    CitationFile(Option<PaperResults>),
}

enum ImportWork {
    Preparing {
        task: Task<ImportResult>,
        working_copy: bool,
    },
    Saving {
        result: ImportResult,
        expected: String,
    },
}

impl ImportWork {
    fn poll(
        &mut self,
        app: &mut EditorApp,
        snapshot: &BibliographySnapshot,
        context: &egui::Context,
    ) -> LatestJobPoll<ImportResult> {
        match self {
            Self::Preparing { task, working_copy } => {
                let outcome = task.job.poll();
                if !*working_copy {
                    return outcome;
                }
                let LatestJobPoll::Ready(result) = outcome else {
                    return outcome;
                };
                if !result.added {
                    return LatestJobPoll::Ready(result);
                }
                let source = match snapshot.with_entry(&result.bibtex) {
                    Ok(source) => source,
                    Err(e) => return LatestJobPoll::Failed(e),
                };
                let path = &snapshot.path;
                let before = snapshot.original();
                let saved = if snapshot.exists {
                    app.update_overleaf_source(path, before, &source, context)
                } else {
                    app.create_overleaf_local_entry(path, Some(source.clone()), false)
                };
                if let Err(error) = saved {
                    return LatestJobPoll::Failed(error);
                }
                *self = Self::Saving {
                    result,
                    expected: source,
                };
                context.request_repaint();
                LatestJobPoll::Pending
            }
            Self::Saving { result, expected } => {
                match app.overleaf_source_committed(&snapshot.path, expected) {
                    Ok(true) => LatestJobPoll::Ready(result.clone()),
                    Ok(false) => LatestJobPoll::Pending,
                    Err(error) => LatestJobPoll::Failed(error),
                }
            }
        }
    }
}

enum Completion {
    CitationFile(PathBuf),
    Imported(ImportResult),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyOwner {
    Metadata,
    Manual,
}

struct CitationKeyDraft {
    canonical: bool,
    pattern_text: String,
    pattern: Result<KeyPattern, String>,
}

impl CitationKeyDraft {
    fn new(canonical: bool, pattern_text: String) -> Self {
        let pattern = KeyPattern::parse(&pattern_text);
        Self {
            canonical,
            pattern_text,
            pattern,
        }
    }

    fn key_from(&self, bibtex: &str) -> Result<String, String> {
        if self.canonical {
            self.pattern
                .as_ref()
                .map_err(Clone::clone)?
                .generate(bibtex)
        } else {
            citation_import::bibtex::parse_entry(bibtex).map(|entry| entry.key)
        }
    }
}

pub(super) struct Dialog {
    query: String,
    source: Source,
    destination: String,
    key: String,
    key_owner: KeyOwner,
    key_draft: CitationKeyDraft,
    bibtex: String,
    phase: Phase,
    target: Option<Target>,
    insert: bool,
    error: Option<String>,
    focus: bool,
    composing: Option<egui::Id>,
    pub(super) edit_events: Vec<egui::Event>,
}
#[derive(Default)]
enum Phase {
    #[default]
    Query,
    PickerRequested(PickerPurpose),
    Picking {
        purpose: PickerPurpose,
        picker: PendingDialog<()>,
    },
    Searching(Task<Vec<SearchHit>>),
    Results(PaperResults),
    LookingUp {
        task: Task<Loaded>,
        papers: Option<PaperResults>,
    },
    Review {
        snapshot: Option<Arc<BibliographySnapshot>>,
        provider: &'static str,
        papers: Option<PaperResults>,
    },
    Importing {
        snapshot: Arc<BibliographySnapshot>,
        provider: &'static str,
        papers: Option<PaperResults>,
        task: ImportWork,
    },
    Imported {
        snapshot: Arc<BibliographySnapshot>,
        provider: &'static str,
        key: String,
        added: bool,
    },
}
struct Task<T> {
    job: LatestJob<T>,
    cancel: Arc<AtomicBool>,
}
impl<T> Drop for Task<T> {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Submit,
    SelectPaper(usize),
    OpenPaper(usize),
    Import,
    Copy,
    Back,
    PickBibliography,
    PickCitationFile,
    Open,
    Close,
}
impl Dialog {
    pub(super) fn activity(&self) -> crate::activity::Activity {
        use crate::activity::Activity;
        match self.phase {
            Phase::Searching(_) | Phase::LookingUp { .. } | Phase::Importing { .. } => {
                Activity::Running
            }
            Phase::PickerRequested(_) | Phase::Picking { .. } => Activity::Pending("Choose a file"),
            _ => self
                .error
                .as_ref()
                .map_or(Activity::Idle, |error| Activity::Failed(error.clone())),
        }
    }
    fn busy(&self) -> bool {
        matches!(
            self.phase,
            Phase::Searching(_)
                | Phase::LookingUp { .. }
                | Phase::Importing { .. }
                | Phase::PickerRequested(_)
                | Phase::Picking { .. }
        )
    }
    fn snapshot(&self) -> Option<&Arc<BibliographySnapshot>> {
        match &self.phase {
            Phase::Review { snapshot, .. } => snapshot.as_ref(),
            Phase::Importing { snapshot, .. } | Phase::Imported { snapshot, .. } => Some(snapshot),
            _ => None,
        }
    }
    fn provider(&self) -> Option<&'static str> {
        match self.phase {
            Phase::Review { provider, .. }
            | Phase::Importing { provider, .. }
            | Phase::Imported { provider, .. } => Some(provider),
            _ => None,
        }
    }
    fn completed(&self) -> Option<(&str, bool)> {
        if let Phase::Imported { key, added, .. } = &self.phase {
            Some((key, *added))
        } else {
            None
        }
    }

    fn primary_action(&self) -> Option<Action> {
        match self.phase {
            Phase::Query if !self.query.trim().is_empty() => Some(Action::Submit),
            Phase::Review {
                snapshot: Some(_), ..
            } if self.review_key_ready() => Some(Action::Import),
            Phase::Imported { .. } => Some(Action::Close),
            _ => None,
        }
    }

    fn can_go_back(&self) -> bool {
        matches!(
            self.phase,
            Phase::Searching(_)
                | Phase::Results(_)
                | Phase::LookingUp { .. }
                | Phase::Review { .. }
        )
    }

    fn focused_field(&self, context: &egui::Context) -> Option<egui::Id> {
        let text_fields: &[&str] = match self.phase {
            Phase::Query => &[QUERY_FIELD, DESTINATION_FIELD],
            Phase::Review { .. } => &[KEY_FIELD, KEY_PATTERN_FIELD, BIBTEX_FIELD],
            _ => return None,
        };
        let focused = context.memory(|memory| memory.focused())?;
        text_fields
            .iter()
            .any(|field| viewport_scoped_id(context, field) == focused)
            .then_some(focused)
    }

    fn keyboard_action(
        &mut self,
        context: &egui::Context,
        shortcuts: &ShortcutBindings,
    ) -> Option<Action> {
        let field = self.focused_field(context);
        let primary = if matches!(self.phase, Phase::Query) {
            // The input batch may contain new query text before Enter. Check
            // the final query after the text widget has handled those edits.
            Some(Action::Submit)
        } else {
            self.primary_action()
        };
        let can_accept = primary.is_some()
            && (field.is_some()
                || !crate::shortcuts::focused_widget_owns_dialog_return(context, shortcuts));
        let can_go_back = field.is_none() && self.can_go_back();
        context.input_mut(|input| {
            self.composing = self.composing.filter(|owner| field == Some(*owner));
            let mut composing = self.composing.is_some();
            if let Some(field) = field {
                for event in &input.events {
                    match event {
                        egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => {
                            self.composing = (!text.is_empty()).then_some(field);
                            composing |= self.composing.is_some();
                        }
                        egui::Event::Ime(egui::ImeEvent::Commit(_)) => {
                            self.composing = None;
                            composing = true;
                        }
                        _ => {}
                    }
                }
            }
            if !input.focused || composing {
                return None;
            }
            match crate::shortcuts::consume_dialog_action(input, shortcuts, |action| match action {
                ShortcutAction::AcceptDialog => can_accept,
                ShortcutAction::CancelDialog => true,
                ShortcutAction::BackDialog => can_go_back,
                _ => false,
            }) {
                Some(ShortcutAction::AcceptDialog) => primary,
                Some(ShortcutAction::CancelDialog) => Some(Action::Close),
                Some(ShortcutAction::BackDialog) => Some(Action::Back),
                _ => None,
            }
        })
    }

    fn submit(&mut self, context: &egui::Context, dirty: Vec<PathBuf>) {
        if !matches!(self.phase, Phase::Query) || self.query.trim().is_empty() {
            return;
        }
        match classify_query(&self.query) {
            Ok(Some(identifier)) => {
                self.start_lookup(context, dirty, LookupInput::Online(identifier), None);
            }
            Ok(None) => self.start_search(context),
            Err(error) => self.error = Some(error),
        }
    }

    fn start_search(&mut self, context: &egui::Context) {
        self.error = None;
        let query = self.query.trim().to_owned();
        let source = self.source;
        let cancel = Arc::<AtomicBool>::default();
        let token = cancel.clone();
        let mut job = LatestJob::default();
        match job.start_and_repaint("Search papers", context, move || {
            search_papers(&query, source, &token)
        }) {
            Ok(()) => self.phase = Phase::Searching(Task { job, cancel }),
            Err(error) => self.error = Some(error),
        }
    }

    fn select_paper(&mut self, index: usize, context: &egui::Context, dirty: Vec<PathBuf>) {
        let Phase::Results(papers) = &self.phase else {
            return;
        };
        if let Some(hit) = papers.get(index) {
            self.start_lookup(
                context,
                dirty,
                LookupInput::Online(hit.identifier.clone()),
                Some(papers.clone()),
            );
        }
    }

    fn paper_url(&self, index: usize) -> Option<String> {
        let Phase::Results(papers) = &self.phase else {
            return None;
        };
        let hit = papers.get(index)?;
        Some(citation_import::record_link(&hit.identifier).1)
    }

    fn read_citation_file(&mut self, context: &egui::Context, dirty: Vec<PathBuf>, path: PathBuf) {
        let papers = match &self.phase {
            Phase::Query => None,
            Phase::Results(papers) => Some(papers.clone()),
            _ => return,
        };
        self.start_lookup(context, dirty, LookupInput::File(path), papers);
    }

    fn start_lookup(
        &mut self,
        context: &egui::Context,
        dirty: Vec<PathBuf>,
        input: LookupInput,
        papers: Option<PaperResults>,
    ) {
        self.error = None;
        let source = self.source;
        let path = PathBuf::from(self.destination.trim());
        let cancel = Arc::<AtomicBool>::default();
        let token = cancel.clone();
        let mut job = LatestJob::default();
        match job.start_and_repaint("Load citation", context, move || {
            let result = match input {
                LookupInput::Online(identifier) => lookup_metadata(&identifier, source, &token),
                LookupInput::File(path) => citation_import::read_export(&path, &token),
            }?;
            let snapshot = if path.as_os_str().is_empty() {
                Ok(None)
            } else {
                reject_dirty_bibliography(&path, &dirty)
                    .and_then(|()| BibliographySnapshot::read(&path))
                    .map(|snapshot| Some(Arc::new(snapshot)))
            };
            Ok(Loaded { result, snapshot })
        }) {
            Ok(()) => {
                self.phase = Phase::LookingUp {
                    task: Task { job, cancel },
                    papers,
                }
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn back(&mut self) {
        self.phase = match &self.phase {
            Phase::Searching(_) | Phase::Results(_) => Phase::Query,
            Phase::Review { papers, .. } | Phase::LookingUp { papers, .. } => {
                papers.clone().map_or(Phase::Query, Phase::Results)
            }
            _ => return,
        };
        self.error = None;
        self.focus = matches!(self.phase, Phase::Query);
    }

    fn review_key_ready(&self) -> bool {
        self.key_owner == KeyOwner::Manual
            || !self.key_draft.canonical
            || self.key_draft.pattern.is_ok()
    }

    fn refresh_suggested_key(&mut self) {
        if self.key_owner == KeyOwner::Metadata
            && let Ok(key) = self.key_draft.key_from(&self.bibtex)
        {
            self.key = key;
        }
    }

    fn import(&mut self, context: &egui::Context, dirty: Vec<PathBuf>, working_copy: bool) {
        if self.primary_action() != Some(Action::Import) {
            return;
        }
        let Phase::Review {
            snapshot: Some(snapshot),
            provider,
            papers,
        } = &self.phase
        else {
            return;
        };
        let snapshot = snapshot.clone();
        let provider = *provider;
        let papers = papers.clone();
        let target = snapshot.clone();
        let key = self.key.clone();
        let bibtex = self.bibtex.clone();
        let cancel = Arc::<AtomicBool>::default();
        let token = cancel.clone();
        self.error = None;
        let mut job = LatestJob::default();
        match job.start_and_repaint("Import citation", context, move || {
            reject_dirty_bibliography(&target.path, &dirty)?;
            let reviewed = citation_import::rekey(&bibtex, &key)?;
            if working_copy {
                target.plan(&reviewed)
            } else {
                target.import(&reviewed, &token)
            }
        }) {
            Ok(()) => {
                self.phase = Phase::Importing {
                    snapshot,
                    provider,
                    papers,
                    task: ImportWork::Preparing {
                        task: Task { job, cancel },
                        working_copy,
                    },
                }
            }
            Err(error) => self.error = Some(error),
        }
    }
    fn poll(&mut self, context: &egui::Context, app: &mut EditorApp) -> Option<Completion> {
        if matches!(self.phase, Phase::Picking { .. }) {
            let Phase::Picking { purpose, picker } = std::mem::take(&mut self.phase) else {
                unreachable!()
            };
            let mut picker = Some(picker);
            if let DialogPoll::Ready { selection, .. } =
                crate::workflow::poll_dialog(&mut picker, context)
            {
                match purpose {
                    PickerPurpose::Bibliography => {
                        if let Some(file) = selection {
                            self.destination = file.path().to_string_lossy().into_owned();
                        }
                    }
                    PickerPurpose::CitationFile(papers) => {
                        self.phase = papers.map_or(Phase::Query, Phase::Results);
                        self.focus = matches!(self.phase, Phase::Query);
                        return selection
                            .map(|file| Completion::CitationFile(file.path().to_owned()));
                    }
                }
            } else if let Some(picker) = picker {
                self.phase = Phase::Picking { purpose, picker };
            }
        }
        match &mut self.phase {
            Phase::Searching(task) => match task.job.poll() {
                LatestJobPoll::Ready(papers) => {
                    self.phase = Phase::Results(papers.into());
                }
                LatestJobPoll::Failed(error) => {
                    self.phase = Phase::Query;
                    self.error = Some(error);
                    self.focus = true;
                }
                _ => {}
            },
            Phase::LookingUp { task, papers } => match task.job.poll() {
                LatestJobPoll::Ready(loaded) => {
                    self.key = loaded.result.key;
                    self.bibtex = loaded.result.bibtex;
                    self.key_owner = KeyOwner::Metadata;
                    let snapshot = match loaded.snapshot {
                        Ok(snapshot) => {
                            self.error = None;
                            snapshot
                        }
                        Err(error) => {
                            self.error = Some(error);
                            None
                        }
                    };
                    self.phase = Phase::Review {
                        snapshot,
                        provider: loaded.result.provider,
                        papers: papers.take(),
                    };
                    self.refresh_suggested_key();
                }
                LatestJobPoll::Failed(error) => {
                    self.phase = papers.take().map_or(Phase::Query, Phase::Results);
                    self.error = Some(error);
                    self.focus = matches!(self.phase, Phase::Query);
                }
                _ => {}
            },
            Phase::Importing { task, snapshot, .. } => match task.poll(app, snapshot, context) {
                LatestJobPoll::Ready(result) => {
                    let Phase::Importing {
                        snapshot, provider, ..
                    } = std::mem::take(&mut self.phase)
                    else {
                        unreachable!()
                    };
                    self.phase = Phase::Imported {
                        snapshot,
                        provider,
                        key: result.key.clone(),
                        added: result.added,
                    };
                    return Some(Completion::Imported(result));
                }
                LatestJobPoll::Failed(error) => {
                    let Phase::Importing {
                        snapshot,
                        provider,
                        papers,
                        ..
                    } = std::mem::take(&mut self.phase)
                    else {
                        unreachable!()
                    };
                    self.phase = Phase::Review {
                        snapshot: Some(snapshot),
                        provider,
                        papers,
                    };
                    self.error = Some(error);
                }
                _ => {}
            },
            _ => {}
        }
        None
    }
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    fn phase(&self) -> &'static str {
        match self.phase {
            Phase::Query => "query",
            Phase::PickerRequested(_) | Phase::Picking { .. } => "picking",
            Phase::Searching(_) => "searching",
            Phase::Results(_) => "results",
            Phase::LookingUp { .. } => "looking_up",
            Phase::Review { .. } => "reviewing",
            Phase::Importing { .. } => "importing",
            Phase::Imported { .. } => "imported",
        }
    }
}

fn classify_query(query: &str) -> Result<Option<Identifier>, String> {
    let query = query.trim();
    match Identifier::parse(query) {
        Ok(identifier) => Ok(Some(identifier)),
        Err(error)
            if query.contains("://")
                || query.starts_with("www.")
                || query.starts_with("10.")
                || query.split_once(':').is_some_and(|(prefix, _)| {
                    [
                        "doi", "arxiv", "zbmath", "zbl", "hexagon", "http", "https", "file", "data",
                    ]
                    .iter()
                    .any(|known| prefix.eq_ignore_ascii_case(known))
                }) =>
        {
            Err(error)
        }
        Err(_) => Ok(None),
    }
}

fn search_papers(
    query: &str,
    source: Source,
    cancel: &AtomicBool,
) -> Result<Vec<SearchHit>, String> {
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    if query == "Tiptoptyp paper discovery fixture"
        && crate::desktop_test::enabled()
        && std::env::var_os("TIPTOPTYP_UI_TEST_CITATION_METADATA").is_some()
    {
        if cancel.load(Ordering::Acquire) {
            return Err("Citation search cancelled.".into());
        }
        return Ok([
            (
                "10.5555/tiptoptyp-desktop-decoy",
                "A different mathematical paper",
            ),
            (
                "10.5555/tiptoptyp-desktop-test",
                "A deterministic metadata fixture",
            ),
        ]
        .into_iter()
        .map(|(doi, title)| SearchHit {
            identifier: Identifier::Doi(doi.into()),
            title: title.into(),
            authors: "Alice Example".into(),
            year: Some(2026),
            venue: Some("Fixture Journal".into()),
        })
        .collect());
    }
    citation_import::search(query, source, cancel)
}

fn lookup_metadata(
    identifier: &Identifier,
    source: Source,
    cancel: &AtomicBool,
) -> Result<LookupResult, String> {
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    if let Identifier::Doi(doi) = identifier
        && matches!(
            doi.as_str(),
            "10.5555/tiptoptyp-desktop-test" | "10.5555/tiptoptyp-desktop-decoy"
        )
        && crate::desktop_test::enabled()
        && let Some(path) = std::env::var_os("TIPTOPTYP_UI_TEST_CITATION_METADATA")
    {
        use std::io::Read;
        let mut bibtex = String::new();
        std::fs::File::open(path)
            .map_err(|e| e.to_string())?
            .take(256 * 1024 + 1)
            .read_to_string(&mut bibtex)
            .map_err(|e| e.to_string())?;
        if bibtex.len() > 256 * 1024 {
            return Err("The citation entry is too large.".into());
        }
        if cancel.load(Ordering::Acquire) {
            return Err("Citation import cancelled.".into());
        }
        let entry = citation_import::parse_entry(&bibtex)?;
        // Validate the actual parsed DOI field, never inject UI state.
        if entry.doi().as_deref() != Some(doi.as_str()) {
            return Err("The native-test citation fixture has the wrong DOI.".into());
        }
        return Ok(LookupResult {
            key: entry.key,
            bibtex: entry.bibtex,
            provider: match source {
                Source::Automatic => "Crossref BibTeX",
                Source::Publisher => "Publisher BibTeX",
                Source::ZbMath => "zbMATH BibTeX",
            },
        });
    }
    citation_import::lookup(identifier, source, cancel)
}

// Canonical alias checks belong to the job, never the frame path.
fn reject_dirty_bibliography(path: &Path, dirty: &[PathBuf]) -> Result<(), String> {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    if dirty
        .iter()
        .any(|open| std::fs::canonicalize(open).unwrap_or_else(|_| open.clone()) == resolved)
    {
        return Err("Save the bibliography’s unsaved edits before importing a citation.".into());
    }
    Ok(())
}
fn suggested_bibliography(
    source: &str,
    kind: DocumentKind,
    directory: &Path,
    included: &[PathBuf],
) -> PathBuf {
    for line in source.lines() {
        let line = line.trim_start();
        if line.starts_with('%') || line.starts_with("//") {
            continue;
        }
        let name = if kind == DocumentKind::Tex {
            ["\\addbibresource", "\\bibliography"]
                .iter()
                .find_map(|command| {
                    let rest = line.strip_prefix(command)?.trim_start();
                    let rest = if rest.starts_with('[') {
                        rest.split_once(']')?.1.trim_start()
                    } else {
                        rest
                    };
                    rest.strip_prefix('{')?
                        .split_once('}')
                        .map(|(value, _)| value.split(',').next().unwrap_or(value))
                })
        } else if kind.is_typst() {
            line.strip_prefix("#bibliography")
                .and_then(|rest| rest.trim_start().strip_prefix('('))
                .and_then(|rest| rest.trim_start().strip_prefix('"'))
                .and_then(|rest| rest.split_once('"').map(|(value, _)| value))
        } else {
            None
        };
        if let Some(name) =
            name.filter(|name| !name.is_empty() && !name.contains(['\0', '\\', '#', '{', '}']))
        {
            let mut path = directory.join(name.trim());
            if path.extension().is_none() {
                path.set_extension("bib");
            }
            if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("bib"))
            {
                return path;
            }
        }
    }
    included
        .iter()
        .find(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("bib"))
        })
        .cloned()
        .unwrap_or_else(|| directory.join("references.bib"))
}
fn citation_text(kind: DocumentKind, key: &str) -> String {
    if kind == DocumentKind::Tex {
        format!("\\cite{{{key}}}")
    } else if typst_syntax::is_valid_label_literal_id(key) && !key.ends_with(['.', ':']) {
        format!("@{key}")
    } else {
        // Bare references trim trailing ./: and cannot represent + in BibTeX keys.
        format!("#cite(label(\"{key}\"))")
    }
}
impl EditorApp {
    pub(super) fn begin_citation(&mut self, context: &egui::Context) {
        // Importing into a bibliography does not require a source document.
        // Source insertion is separately bound and validated when requested.
        if self.source_edit_locked() || self.document_flow_busy() {
            return;
        }
        let target =
            (!self.tabs.is_empty() && self.document().kind().is_typst_or_tex()).then(|| Target {
                key: self.document().key(),
                cursor: self.editor_snapshot(context).cursor,
                kind: self.document().kind(),
            });
        let directory = self
            .document()
            .path()
            .as_ref()
            .and_then(|path| path.parent())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.workspace_root.clone());
        let destination = self
            .document()
            .path()
            .as_ref()
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("bib"))
            })
            .cloned()
            .unwrap_or_else(|| {
                suggested_bibliography(
                    self.document().source(),
                    self.document().kind(),
                    &directory,
                    &self.project_index.subfiles,
                )
            })
            .to_string_lossy()
            .into_owned();
        let settings = self.pending_settings.as_ref().unwrap_or(&self.settings);
        self.citation = Some(Dialog {
            query: String::new(),
            source: Source::Automatic,
            destination,
            key: String::new(),
            key_owner: KeyOwner::Metadata,
            key_draft: CitationKeyDraft::new(
                settings.citation_canonical_keys,
                settings.citation_key_pattern.clone(),
            ),
            bibtex: String::new(),
            phase: Phase::Query,
            insert: target.is_some(),
            target,
            error: None,
            focus: true,
            composing: None,
            edit_events: Vec::new(),
        });
        self.formatting.cancel();
        self.clear_editor_hover();
        self.clear_asset_hover();
        self.close_app_popup();
        self.find_bar.close();
        ChildViewHost::close(context, find_bar::VIEWPORT_SALT);
        context.request_repaint();
    }
    pub(super) fn close_citation(&mut self, context: &egui::Context) {
        if self.citation.take().is_some() {
            ChildViewHost::close(context, SALT);
            crate::window_host::return_focus(context);
        }
    }
    fn dirty_bibliographies(&self) -> Vec<PathBuf> {
        self.tabs
            .ids()
            .filter_map(|id| self.document_for_tab(id))
            .filter(|document| document.is_dirty())
            .filter_map(|document| document.path().clone())
            .collect()
    }
    fn insert_imported_citation(&mut self, target: &Target, key: &str) -> Result<(), String> {
        if self.overleaf_source_locked() {
            return Err(
                "Citation saved; wait for Overleaf to finish syncing before inserting it.".into(),
            );
        }
        if self.tabs.is_empty()
            || self.document().key() != target.key
            || self.document().kind() != target.kind
            || !self.document().kind().is_typst_or_tex()
        {
            return Err(
                "Citation saved; the document changed, so no citation was inserted.".into(),
            );
        }
        citation_import::validate_key(key)?;
        let range = target.cursor.as_sorted_char_range();
        let start = range.start.0;
        let bytes = char_range_to_byte_range(self.document().source(), start..range.end.0)
            .ok_or("Citation saved; the insertion point changed.")?;
        let follows_label = self.document().source()[bytes.end..]
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ':' | '.'));
        let text = if target.kind.is_typst() && follows_label {
            format!("#cite(label({key:?}))")
        } else {
            citation_text(target.kind, key)
        };
        self.document_mut()
            .edit(target.cursor, |source| source.replace_range(bytes, &text));
        // The completed review still owns the keyboard. Closing it returns
        // native focus to the source, with the new citation selected.
        self.pending_editor_selection = Some(EditorSelection::PreserveFocus(
            start..start + text.chars().count(),
        ));
        self.find_bar.search.clear();
        self.mark_edited();
        Ok(())
    }
    pub(super) fn show_citation(&mut self, context: &egui::Context, frame: Option<&eframe::Frame>) {
        let Some(dialog) = &mut self.citation else {
            return;
        };
        let child = scoped_child_viewport_id(context, SALT);
        let prior_phase = std::mem::discriminant(&dialog.phase);
        if matches!(dialog.phase, Phase::PickerRequested(_)) {
            let Phase::PickerRequested(purpose) = std::mem::take(&mut dialog.phase) else {
                unreachable!()
            };
            self.pick_citation_file(context, frame, child, purpose);
        }
        let mut dialog = self.citation.take().unwrap();
        let was_searching = matches!(dialog.phase, Phase::Searching(_));
        let completion = dialog.poll(context, self);
        self.citation = Some(dialog);
        let dialog = self.citation.as_mut().unwrap();
        if let Some(Completion::Imported(result)) = completion {
            let insert = dialog.insert.then(|| dialog.target.clone()).flatten();
            let added = result.added;
            let key = result.key;
            if added {
                self.schedule_project_index();
            }
            match insert.map(|target| self.insert_imported_citation(&target, &key)) {
                Some(Ok(())) => {
                    let message = if added {
                        format!("Imported and inserted citation {key}")
                    } else {
                        format!("Inserted existing citation {key}")
                    };
                    self.report_action(NoticeKind::Success, message);
                }
                Some(Err(error)) => {
                    self.citation.as_mut().unwrap().error = Some(error.clone());
                    self.report_action(NoticeKind::Error, error);
                }
                None if added => {
                    self.report_action(NoticeKind::Success, format!("Imported citation {key}"));
                }
                None => {
                    self.report_action(
                        NoticeKind::Info,
                        format!("Citation {key} is already in the bibliography"),
                    );
                }
            }
        } else if let Some(Completion::CitationFile(path)) = completion {
            let dirty = self.dirty_bibliographies();
            let dialog = self.citation.as_mut().unwrap();
            dialog.read_citation_file(context, dirty, path);
            if matches!(dialog.phase, Phase::LookingUp { .. }) {
                self.report_action(NoticeKind::Info, "Reading citation file");
            }
        } else if was_searching && let Phase::Results(papers) = &dialog.phase {
            let message = match papers.len() {
                0 => "No papers found".into(),
                1 => "Found one paper".into(),
                count => format!("Found {count} papers"),
            };
            self.report_action(NoticeKind::Info, message);
        }
        if prior_phase != std::mem::discriminant(&self.citation.as_ref().unwrap().phase) {
            context.request_repaint_of(child);
        }
        let Some(owner) = context.input(|input| input.viewport().inner_rect) else {
            return;
        };
        let owner_id = context.viewport_id();
        let appearance = context.theme();
        let style = context.style_of(appearance);
        let card_style = style.clone();
        self.show_owned_child(
            context,
            ChildViewSpec::modal(SALT, "Import Citation", owner, "citation-import"),
            appearance,
            &style,
            move |app, ui, input| {
                let Some(dialog) = &mut app.citation else {
                    return;
                };
                let shortcuts = app.settings.effective_shortcuts();
                let admitted = app.pending_widget_paste.is_some_and(|pending| {
                    pending.admits(child, ui.ctx().cumulative_frame_nr_for(owner_id))
                });
                let prior_canonical_key = dialog.key_draft.canonical;
                let prior_key_pattern = dialog.key_draft.pattern_text.clone();
                handle_window_management_shortcuts(ui.ctx(), ui.ctx().viewport_id(), &shortcuts);
                let mut action = None;
                if input.close_requested
                    || [ShortcutAction::CloseTab, ShortcutAction::CloseWindow]
                        .into_iter()
                        .any(|action| {
                            shortcuts.binding(action).is_some_and(|key| {
                                ui.input_mut(|input| input.consume_shortcut(&key.egui()))
                            })
                        })
                {
                    action = Some(Action::Close);
                }
                let edits = prepare_child_widget_edit_events(ui.ctx(), &shortcuts, admitted);
                let _queued =
                    crate::child_view::begin_queued_edit_events(ui.ctx(), &mut dialog.edit_events);
                ui.painter()
                    .rect_filled(ui.max_rect(), 0.0, Color32::from_black_alpha(64));
                egui::Area::new(viewport_scoped_id(ui.ctx(), "citation-card"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(ui.ctx(), |ui| {
                        theme::dialog_card_frame(&card_style).show(ui, |ui| {
                            ui.set_width((owner.width() - 48.0).clamp(1.0, 700.0));
                            ui.set_height((owner.height() - 48.0).clamp(1.0, 430.0));
                            if let Some(clicked) = show(ui, dialog, &shortcuts)
                                && action != Some(Action::Close)
                            {
                                action = Some(clicked);
                            }
                        });
                    });
                let canonical_key = (prior_canonical_key != dialog.key_draft.canonical)
                    .then_some(dialog.key_draft.canonical);
                let key_pattern = (prior_key_pattern != dialog.key_draft.pattern_text
                    && dialog.key_draft.pattern.is_ok())
                .then(|| dialog.key_draft.pattern_text.clone());
                if action.is_some()
                    || canonical_key.is_some()
                    || key_pattern.is_some()
                    || edits.paste_requested
                    || edits.requested_paste_admitted
                {
                    app.after_child_paint(ui.ctx(), move |app, context| {
                        if canonical_key.is_some() || key_pattern.is_some() {
                            let mut settings = app.settings_snapshot();
                            if let Some(canonical_key) = canonical_key {
                                settings.citation_canonical_keys = canonical_key;
                            }
                            if let Some(key_pattern) = key_pattern {
                                settings.citation_key_pattern = key_pattern;
                            }
                            app.queue_settings(settings, context);
                        }
                        if edits.requested_paste_admitted {
                            app.pending_widget_paste = None;
                        }
                        if edits.paste_requested {
                            app.request_widget_paste(context, child);
                        }
                        if let Some(action) = action {
                            app.apply_citation_action(action, context);
                            if app.citation.is_some() {
                                context.request_repaint_of(child);
                            }
                        }
                    });
                }
            },
        );
    }

    fn apply_citation_action(&mut self, action: Action, context: &egui::Context) {
        if self.citation.is_none() {
            return;
        }
        match action {
            Action::Close => self.close_citation(context),
            Action::Submit => {
                let dirty = self.dirty_bibliographies();
                let dialog = self.citation.as_mut().unwrap();
                dialog.submit(context, dirty);
                if matches!(dialog.phase, Phase::Searching(_)) {
                    self.report_action(NoticeKind::Info, "Searching for papers");
                }
            }
            Action::SelectPaper(index) => {
                let dirty = self.dirty_bibliographies();
                self.citation
                    .as_mut()
                    .unwrap()
                    .select_paper(index, context, dirty);
            }
            Action::OpenPaper(index) => {
                if let Some(url) = self
                    .citation
                    .as_ref()
                    .and_then(|dialog| dialog.paper_url(index))
                {
                    self.open_external_link(&url);
                }
            }
            Action::Import => {
                let Some(snapshot) = self.citation.as_ref().and_then(|d| d.snapshot()) else {
                    return;
                };
                let destination = canonical_or_absolute(&snapshot.path);
                let working_copy = self.is_overleaf_path(&destination);
                if working_copy
                    && (!self.overleaf_persistent_path(&destination)
                        || destination != snapshot.path)
                {
                    self.citation.as_mut().unwrap().error =
                        Some("Choose a bibliography in the current saved workspace.".into());
                    return;
                }
                if self.overleaf_source_locked() {
                    self.citation.as_mut().unwrap().error = Some(
                        "Wait for Overleaf to finish syncing before importing citations.".into(),
                    );
                    return;
                }
                let dirty = self.dirty_bibliographies();
                self.citation
                    .as_mut()
                    .unwrap()
                    .import(context, dirty, working_copy);
            }
            Action::Copy => {
                let dialog = self.citation.as_mut().unwrap();
                if matches!(dialog.phase, Phase::Review { .. }) {
                    match citation_import::rekey(&dialog.bibtex, &dialog.key) {
                        Ok(entry) => {
                            context.copy_text(entry);
                            self.report_action(NoticeKind::Success, "Copied BibTeX entry");
                        }
                        Err(error) => dialog.error = Some(error),
                    }
                }
            }
            Action::Back => self.citation.as_mut().unwrap().back(),
            Action::Open => {
                let path = self
                    .citation
                    .as_ref()
                    .unwrap()
                    .snapshot()
                    .map(|snapshot| snapshot.path.clone());
                self.close_citation(context);
                if let Some(path) = path {
                    self.open_tab_path(path, context);
                }
            }
            Action::PickBibliography => {
                let dialog = self.citation.as_mut().unwrap();
                if matches!(dialog.phase, Phase::Query) {
                    dialog.phase = Phase::PickerRequested(PickerPurpose::Bibliography);
                }
            }
            Action::PickCitationFile => {
                let papers = match &self.citation.as_ref().unwrap().phase {
                    Phase::Query => None,
                    Phase::Results(papers) => Some(papers.clone()),
                    _ => return,
                };
                self.citation.as_mut().unwrap().phase =
                    Phase::PickerRequested(PickerPurpose::CitationFile(papers));
            }
        }
    }

    fn pick_citation_file(
        &mut self,
        _context: &egui::Context,
        frame: Option<&eframe::Frame>,
        _child: egui::ViewportId,
        purpose: PickerPurpose,
    ) {
        let Some(mut picker) = self.native_file_dialog(frame) else {
            if let PickerPurpose::CitationFile(Some(papers)) = purpose {
                self.citation.as_mut().unwrap().phase = Phase::Results(papers);
            }
            return;
        };
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        if let Some(parent) = crate::native_window::for_viewport(_context, _child) {
            picker = picker.set_parent(&parent);
        }
        let dialog = self.citation.as_mut().unwrap();
        let picker = match &purpose {
            PickerPurpose::Bibliography => {
                if let Some(parent) = Path::new(&dialog.destination)
                    .parent()
                    .filter(|path| path.is_absolute())
                {
                    picker = picker.set_directory(parent);
                }
                PendingDialog::new(
                    (),
                    picker
                        .set_title("Choose bibliography")
                        .add_filter("BibTeX bibliography", &["bib"])
                        .set_file_name("references.bib")
                        .save_file(),
                )
            }
            PickerPurpose::CitationFile(_) => PendingDialog::new(
                (),
                picker
                    .set_title("Open citation file")
                    .add_filter("BibTeX and RIS files", &["bib", "bibtex", "ris"])
                    .pick_file(),
            ),
        };
        dialog.phase = Phase::Picking { purpose, picker };
    }
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    pub(super) fn citation_inspection(&self) -> serde_json::Value {
        let Some(dialog) = &self.citation else {
            return serde_json::json!({"visible":false,"busy":false,"review":false,"completed":false,
                "query_fingerprint":null,"destination_fingerprint":null,"key_fingerprint":null,
                "bibtex_fingerprint":null,"insert":false,"added":null,"error":null});
        };
        let results_count = match &dialog.phase {
            Phase::Results(papers) => Some(papers.len()),
            _ => None,
        };
        serde_json::json!({"visible":true,"busy":dialog.busy(),"phase":dialog.phase(),"review":dialog.provider().is_some(),
            "source":dialog.source.label(),"provider":dialog.provider(),"results_count":results_count,
            "completed":dialog.completed().is_some(),"query_fingerprint":crate::desktop_test::fingerprint(&dialog.query),
            "destination_fingerprint":crate::desktop_test::fingerprint(&dialog.destination),
            "key_fingerprint":crate::desktop_test::fingerprint(&dialog.key),
            "bibtex_fingerprint":crate::desktop_test::fingerprint(&dialog.bibtex),"insert":dialog.insert,
            "added":dialog.completed().map(|(_,added)| added),"error":dialog.error})
    }
}
fn observe(_name: &str, _response: &egui::Response) {
    #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
    crate::desktop_test::observe(&format!("citation.{_name}"), _response);
}

fn show_source(ui: &mut egui::Ui, source: &mut Source) {
    ui.horizontal(|ui| {
        let label = ui.label("Citation source");
        let combo = egui::ComboBox::from_id_salt("citation-source")
            .selected_text(source.label())
            .show_ui(ui, |ui| {
                for option in Source::ALL {
                    let choice = ui.selectable_value(source, option, option.label());
                    observe(
                        match option {
                            Source::Automatic => "source_automatic",
                            Source::Publisher => "source_publisher",
                            Source::ZbMath => "source_zbmath",
                        },
                        &choice,
                    );
                }
            });
        observe("source", &combo.response.labelled_by(label.id));
    });
}

fn show_papers(ui: &mut egui::Ui, papers: &[SearchHit]) -> Option<Action> {
    if papers.is_empty() {
        ui.label("No papers found. Try adding title words or an author name.");
        return None;
    }
    let mut action = None;
    for (index, hit) in papers.iter().enumerate() {
        ui.separator();
        ui.push_id(index, |ui| {
            let title = ui.add(egui::Button::new(egui::RichText::new(&hit.title).strong()).wrap());
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            observe(&format!("paper.{index}"), &title);
            if title.clicked() {
                action = Some(Action::SelectPaper(index));
            }
            let year = hit.year.map(|year| year.to_string());
            let details = [
                Some(hit.authors.as_str()),
                year.as_deref(),
                hit.venue.as_deref(),
            ]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
            if !details.is_empty() {
                ui.label(details);
            }
            let (label, _) = citation_import::record_link(&hit.identifier);
            let link = ui.link(label);
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            observe(&format!("paper_link.{index}"), &link);
            if link.clicked() {
                action = Some(Action::OpenPaper(index));
            }
        });
    }
    action
}

fn show_canonical_key_options(ui: &mut egui::Ui, dialog: &mut Dialog) {
    let enabled = ui.checkbox(
        &mut dialog.key_draft.canonical,
        "Suggest canonical citation key",
    );
    observe("canonical_key", &enabled);
    let mut changed = enabled.changed();
    if dialog.key_draft.canonical {
        ui.horizontal(|ui| {
            let label = ui.label("Citation key pattern").on_hover_text(
                "Start with camelcase, pascalcase, snakecase, or kebabcase.
                 names(N) uses surnames for up to N authors. initials(N) uses their given-name initials.
                 Use year, title(N), or journal(N). N counts words in the title or journal.",
            );
            let response = ui
                .add(
                    egui::TextEdit::singleline(&mut dialog.key_draft.pattern_text)
                        .id(viewport_scoped_id(ui.ctx(), KEY_PATTERN_FIELD))
                        .char_limit(KeyPattern::MAX_LENGTH)
                        .event_filter(TEXT_INPUT)
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(label.id);
            observe("key_pattern", &response);
            if response.changed() {
                dialog.key_draft.pattern = KeyPattern::parse(&dialog.key_draft.pattern_text);
                changed = true;
            }
        });
        if let Err(error) = &dialog.key_draft.pattern {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }
    if changed {
        dialog.key_owner = KeyOwner::Metadata;
        dialog.refresh_suggested_key();
    }
}

fn show(ui: &mut egui::Ui, dialog: &mut Dialog, shortcuts: &ShortcutBindings) -> Option<Action> {
    theme::apply_compact_tool_spacing(ui);
    let keyboard = dialog.keyboard_action(ui.ctx(), shortcuts);
    let mut action = None;
    ui.horizontal(|ui| {
        ui.strong("Import Citation");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let close = icon_button(ui, UiIcon::Close, "Close citation import");
            observe("close", &close);
            if close.clicked() {
                action = Some(Action::Close);
            }
        });
    });
    ui.separator();
    if let Some(error) = &dialog.error {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    let busy = dialog.busy();
    let provider = dialog.provider();
    let review = provider.is_some();
    let papers = match &dialog.phase {
        Phase::Results(papers)
        | Phase::PickerRequested(PickerPurpose::CitationFile(Some(papers)))
        | Phase::Picking {
            purpose: PickerPurpose::CitationFile(Some(papers)),
            ..
        }
        | Phase::LookingUp {
            papers: Some(papers),
            ..
        } => Some(papers.clone()),
        _ => None,
    };
    let can_cancel = matches!(dialog.phase, Phase::Searching(_) | Phase::LookingUp { .. });
    let complete = dialog.completed().is_some();
    let scroll_owner = if papers.is_some() {
        egui::Id::new(("citation-results", dialog.query.as_str()))
    } else if review {
        egui::Id::new("citation-review")
    } else {
        egui::Id::new("citation-query")
    };
    let bounds = ui.available_rect_before_wrap();
    let footer_height = ui.spacing().interact_size.y * 2.0 + ui.spacing().item_spacing.y;
    let split = (bounds.bottom() - footer_height).max(bounds.top());
    let body = Rect::from_min_max(bounds.min, Pos2::new(bounds.right(), split));
    ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt("citation-body")
            .max_rect(body),
        |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(body));
            egui::ScrollArea::vertical()
                .id_salt(scroll_owner)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_enabled_ui(!busy && !complete, |ui| {
                        if let Some(papers) = papers.as_deref() {
                            ui.label(&dialog.query);
                            show_source(ui, &mut dialog.source);
                            if let Some(selection) = show_papers(ui, papers) {
                                action = Some(selection);
                            }
                        } else if !review {
                            let label = ui.label("Title, author, keywords, DOI, or paper link");
                            let response = ui.add(
                                egui::TextEdit::singleline(&mut dialog.query)
                                    .id(viewport_scoped_id(ui.ctx(), QUERY_FIELD))
                                    .event_filter(TEXT_INPUT)
                                    .return_key(None)
                                    .desired_width(f32::INFINITY),
                            );
                            let response = response.labelled_by(label.id);
                            observe("query", &response);
                            if dialog.focus {
                                response.request_focus();
                                dialog.focus = false;
                            }
                            show_source(ui, &mut dialog.source);
                            ui.label("Bibliography");
                            ui.horizontal(|ui| {
                                let width = (ui.available_width() - 76.0).max(1.0);
                                let field = ui.add(
                                    egui::TextEdit::singleline(&mut dialog.destination)
                                        .id(viewport_scoped_id(ui.ctx(), DESTINATION_FIELD))
                                        .event_filter(TEXT_INPUT)
                                        .desired_width(width),
                                );
                                field.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::TextEdit,
                                        true,
                                        "Bibliography",
                                    )
                                });
                                observe("destination", &field);
                                let choose = ui.button("Choose…");
                                observe("choose", &choose);
                                if choose.clicked() {
                                    action = Some(Action::PickBibliography);
                                }
                            });
                        } else if let Some(provider) = provider {
                            ui.label(provider);
                            if let Some(snapshot) = dialog.snapshot() {
                                let operation = if snapshot.exists {
                                    "Append to"
                                } else {
                                    "Create"
                                };
                                ui.weak(format!("{operation} {}", snapshot.path.display()));
                            }
                            show_canonical_key_options(ui, dialog);
                            ui.horizontal(|ui| {
                                let label = ui.label("Citation key");
                                let response = ui.add(
                                    egui::TextEdit::singleline(&mut dialog.key)
                                        .id(viewport_scoped_id(ui.ctx(), KEY_FIELD))
                                        .event_filter(TEXT_INPUT)
                                        .desired_width(240.0),
                                );
                                let response = response.labelled_by(label.id);
                                observe("key", &response);
                                if response.changed() {
                                    dialog.key_owner = KeyOwner::Manual;
                                }
                            });
                            let field = ui.add(
                                egui::TextEdit::multiline(&mut dialog.bibtex)
                                    .id(viewport_scoped_id(ui.ctx(), BIBTEX_FIELD))
                                    .event_filter(TEXT_INPUT)
                                    .code_editor()
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(9),
                            );
                            field.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::WidgetType::TextEdit,
                                    true,
                                    "BibTeX entry",
                                )
                            });
                            observe("bibtex", &field);
                            if field.changed() {
                                dialog.refresh_suggested_key();
                            }
                        }
                        if papers.is_none() && dialog.target.is_some() {
                            let insert =
                                ui.checkbox(&mut dialog.insert, "Insert citation at selection");
                            observe("insert", &insert);
                        }
                    });
                    if let Some((key, added)) = dialog.completed() {
                        ui.colored_label(
                            ui.visuals().selection.stroke.color,
                            if added {
                                format!("Imported {key}")
                            } else {
                                format!("Already in bibliography: {key}")
                            },
                        );
                    }
                });
        },
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt("citation-footer")
            .max_rect(Rect::from_min_max(
                Pos2::new(bounds.left(), split),
                bounds.max,
            )),
        |ui| {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if complete {
                    let open = ui
                        .push_id("open-bibliography", |ui| ui.button("Open bibliography"))
                        .inner;
                    observe("open", &open);
                    if open.clicked() {
                        action = Some(Action::Open);
                    }
                    let done = ui.push_id("done", |ui| ui.button("Done")).inner;
                    observe("done", &done);
                    if done.clicked() {
                        action = Some(Action::Close);
                    }
                } else {
                    if review || papers.is_some() || can_cancel {
                        let back = ui
                            .push_id("back", |ui| {
                                let label = if can_cancel { "Cancel" } else { "Back" };
                                ui.add_enabled(dialog.can_go_back(), egui::Button::new(label))
                            })
                            .inner;
                        observe("back", &back);
                        if back.clicked() {
                            action = Some(Action::Back);
                        }
                    }
                    if review {
                        let copy = ui.add_enabled(
                            !busy && dialog.review_key_ready(),
                            egui::Button::new("Copy BibTeX"),
                        );
                        observe("copy", &copy);
                        if copy.clicked() {
                            action = Some(Action::Copy);
                        }
                    }
                    if matches!(dialog.phase, Phase::Query | Phase::Results(_)) {
                        let open_file = ui.button("Open citation file…");
                        observe("open_file", &open_file);
                        if open_file.clicked() {
                            action = Some(Action::PickCitationFile);
                        }
                    }
                    if papers.is_none() {
                        let primary = dialog.primary_action();
                        let button = ui
                            .push_id(if review { "import" } else { "lookup" }, |ui| {
                                ui.add_enabled(
                                    primary.is_some(),
                                    egui::Button::new(if review {
                                        "Import"
                                    } else {
                                        "Find citation"
                                    }),
                                )
                            })
                            .inner;
                        observe(if review { "import" } else { "lookup" }, &button);
                        if button.clicked() {
                            action = primary;
                        }
                    }
                    if busy {
                        ui.spinner();
                        ui.weak(match dialog.phase {
                            Phase::Searching(_) => "Searching papers…",
                            Phase::PickerRequested(_) | Phase::Picking { .. } => "Choosing a file…",
                            Phase::Importing { .. } => "Saving…",
                            _ => "Looking up…",
                        });
                    }
                }
            });
        },
    );
    match (keyboard, action) {
        (_, Some(Action::Close)) => Some(Action::Close),
        (Some(Action::Submit), _) => dialog.primary_action().or(action),
        _ => keyboard.or(action),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };

    fn fixture() -> Dialog {
        Dialog {
            query: "10.5555/tiptoptyp-desktop-test".into(),
            source: Source::Automatic,
            destination: "/tmp/references.bib".into(),
            key: "Fixture2026".into(),
            key_owner: KeyOwner::Metadata,
            key_draft: CitationKeyDraft::new(true, citation_import::bibtex::DEFAULT_KEY_PATTERN.into()),
            bibtex: "@article{Fixture2026, title={A reviewed title}, doi={10.5555/tiptoptyp-desktop-test}}".into(),
            phase: Phase::Query,
            target: None,
            insert: false,
            error: None,
            focus: true,
            composing: None,
            edit_events: Vec::new(),
        }
    }
    fn complete_fixture(dialog: &mut Dialog, key: &str, added: bool) {
        let snapshot = dialog.snapshot().cloned().unwrap_or_else(|| {
            let directory = tempfile::tempdir().unwrap();
            Arc::new(BibliographySnapshot::read(&directory.path().join("references.bib")).unwrap())
        });
        dialog.phase = Phase::Imported {
            snapshot,
            provider: "Publisher BibTeX",
            key: key.into(),
            added,
        };
    }
    #[test]
    fn paper_link_opens_the_selected_record_without_starting_a_lookup() {
        let dialog = Dialog {
            phase: Phase::Results(Arc::from([
                SearchHit {
                    identifier: Identifier::ZbMath("6383667".into()),
                    title: "A zbMATH result".into(),
                    authors: String::new(),
                    year: None,
                    venue: None,
                },
                SearchHit {
                    identifier: Identifier::Doi("10.5555/published-result".into()),
                    title: "A published result".into(),
                    authors: String::new(),
                    year: None,
                    venue: None,
                },
            ])),
            ..fixture()
        };
        let mut harness = harness(dialog);
        harness.run();
        harness.get_by_label("Open zbMATH").click();
        harness.step();
        assert_eq!(harness.state().1, Some(Action::OpenPaper(0)));
        assert_eq!(
            harness.state().0.paper_url(0).as_deref(),
            Some("https://zbmath.org/6383667")
        );
        harness.get_by_label("Open DOI").focus();
        harness.step();
        harness.key_press(egui::Key::Enter);
        harness.step();
        assert_eq!(harness.state().1, Some(Action::OpenPaper(1)));
        assert_eq!(
            harness.state().0.paper_url(1).as_deref(),
            Some("https://doi.org/10.5555/published-result")
        );
        assert!(harness.state().0.paper_url(2).is_none());
    }

    #[test]
    fn activity_keeps_pending_picker_and_explicit_import_errors_visible() {
        use crate::activity::Activity;
        let mut dialog = fixture();
        assert_eq!(dialog.activity(), Activity::Idle);
        dialog.error = Some("The bibliography changed".into());
        assert_eq!(
            dialog.activity(),
            Activity::Failed("The bibliography changed".into())
        );
        dialog.phase = Phase::Picking {
            purpose: PickerPurpose::Bibliography,
            picker: PendingDialog::new(
                (),
                std::future::poll_fn(|_| panic!("Activity must not poll file dialogs")),
            ),
        };
        assert_eq!(dialog.activity(), Activity::Pending("Choose a file"));
        assert_eq!(dialog.activity(), Activity::Pending("Choose a file"));
        assert!(matches!(dialog.phase, Phase::Picking { .. }));
        assert!(!matches!(
            dialog.phase,
            Phase::Searching(_) | Phase::LookingUp { .. } | Phase::Importing { .. }
        ));
        dialog.phase = Phase::Query;
        dialog.error = None;
        complete_fixture(&mut dialog, "Fixture2026", true);
        assert_eq!(dialog.activity(), Activity::Idle);
    }

    fn harness(dialog: Dialog) -> Harness<'static, (Dialog, Option<Action>)> {
        harness_with_shortcuts(dialog, AppSettings::default().effective_shortcuts())
    }

    fn harness_with_shortcuts(
        dialog: Dialog,
        shortcuts: ShortcutBindings,
    ) -> Harness<'static, (Dialog, Option<Action>)> {
        let mut fonts_ready = false;
        Harness::builder()
            .with_size(Vec2::new(480.0, 330.0))
            .build_ui_state(
                move |ui, state: &mut (Dialog, Option<Action>)| {
                    if !fonts_ready {
                        theme::configure_test_fonts(ui.ctx());
                        fonts_ready = true;
                        return;
                    }
                    let _edits = prepare_child_widget_edit_events(ui.ctx(), &shortcuts, false);
                    // Key press and release are separate frames in egui_kittest.
                    if let Some(action) = show(ui, &mut state.0, &shortcuts) {
                        state.1 = Some(action);
                    }
                },
                (dialog, None),
            )
    }

    #[test]
    fn lookup_requires_a_query_and_enter_submits_even_without_a_bibliography() {
        let query_label = "Title, author, keywords, DOI, or paper link";
        let mut dialog = fixture();
        dialog.query.clear();
        let mut harness = harness(dialog);
        harness.run();
        assert!(
            harness
                .get_by_label("Find citation")
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            !harness
                .get_by_label("Open citation file…")
                .accesskit_node()
                .is_disabled()
        );
        harness.get_by_label(query_label).focus();
        harness.step();
        assert!(harness.get_by_label(query_label).is_focused());
        harness
            .get_by_label(query_label)
            .type_text("10.1111/old-query");
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.step();
        harness
            .get_by_label(query_label)
            .type_text("10.5555/tiptoptyp-desktop-test");
        harness.run();
        assert_eq!(harness.state().0.query, "10.5555/tiptoptyp-desktop-test");
        assert!(
            !harness
                .get_by_label("Find citation")
                .accesskit_node()
                .is_disabled()
        );
        assert!(harness.get_by_label(query_label).is_focused());
        harness.state_mut().0.destination.clear();
        harness.state_mut().1 = None;
        harness.key_press(egui::Key::Enter);
        harness.step();
        assert_eq!(harness.state().1, Some(Action::Submit));
    }

    #[test]
    fn paper_titles_and_authors_search_while_identifiers_are_looked_up_exactly() {
        for query in [
            "Ngô fundamental lemma",
            "Maynard",
            "Title: A paper on primes",
        ] {
            assert!(classify_query(query).unwrap().is_none());
        }
        for query in [
            "10.5555/example",
            "arXiv:2401.01234",
            "https://zbmath.org/6383667",
        ] {
            assert!(classify_query(query).unwrap().is_some());
        }
        for query in [
            "doi:10.invalid",
            "file:///tmp/private.pdf",
            "https://127.0.0.1/x",
        ] {
            assert!(classify_query(query).is_err());
        }
    }

    #[test]
    fn picking_a_paper_and_going_back_preserves_the_ranked_results() {
        let mut dialog = fixture();
        dialog.query = "Author title keywords".into();
        let papers: PaperResults = ["First matched paper", "Second matched paper"]
            .into_iter()
            .enumerate()
            .map(|(index, title)| SearchHit {
                identifier: Identifier::Doi(format!("10.1000/paper{index}")),
                title: title.into(),
                authors: "A. Author".into(),
                year: Some(2026),
                venue: Some("Example Journal".into()),
            })
            .collect::<Vec<_>>()
            .into();
        dialog.phase = Phase::Results(papers.clone());
        let mut harness = harness(dialog);
        harness.run();
        harness.get_by_label("Open citation file…").click();
        harness.run();
        assert_eq!(harness.state().1, Some(Action::PickCitationFile));

        let dialog = &mut harness.state_mut().0;
        let destination = dialog.destination.clone();
        dialog.phase = Phase::Picking {
            purpose: PickerPurpose::CitationFile(Some(papers.clone())),
            picker: PendingDialog::new((), std::future::ready(None)),
        };
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, PathBuf::from("/tmp"));
        assert!(dialog.poll(&context, &mut app).is_none());
        assert!(matches!(&dialog.phase, Phase::Results(found) if Arc::ptr_eq(found, &papers)));
        assert_eq!(dialog.destination, destination);
        harness.run();
        harness.get_by_label("Second matched paper").click();
        harness.run();
        assert_eq!(harness.state().1, Some(Action::SelectPaper(1)));

        let dialog = &mut harness.state_mut().0;
        let cancel = Arc::<AtomicBool>::default();
        dialog.phase = Phase::LookingUp {
            task: Task {
                job: LatestJob::default(),
                cancel: cancel.clone(),
            },
            papers: Some(papers.clone()),
        };
        dialog.back();
        assert!(cancel.load(Ordering::Acquire));
        assert!(matches!(&dialog.phase, Phase::Results(found) if Arc::ptr_eq(found, &papers)));

        dialog.phase = Phase::Review {
            snapshot: None,
            provider: "Publisher BibTeX",
            papers: Some(papers.clone()),
        };
        for _ in 0..2 {
            harness.state_mut().1 = None;
            harness.run();
            harness.key_press(egui::Key::Backspace);
            harness.step();
            assert_eq!(harness.state().1, Some(Action::Back));
            harness.state_mut().0.back();
            if let Phase::Results(found) = &harness.state().0.phase {
                assert!(Arc::ptr_eq(found, &papers));
            }
        }
        assert!(matches!(harness.state().0.phase, Phase::Query));
        assert_eq!(harness.state().0.query, "Author title keywords");
    }

    #[test]
    fn review_recomputes_canonical_keys_and_can_restore_the_exported_key() {
        let mut dialog = fixture();
        dialog.bibtex = "@article{PublisherKey, author={Example, Alice}, title={A downloaded title}, year={2026}}".into();
        dialog.phase = Phase::Review {
            snapshot: None,
            provider: "Publisher BibTeX",
            papers: None,
        };
        dialog.refresh_suggested_key();
        assert_eq!(dialog.key, "example2026ADownloaded");
        let mut harness = harness(dialog);
        harness.run();
        harness
            .get_by_label("Suggest canonical citation key")
            .click();
        harness.run();
        assert_eq!(harness.state().0.key, "PublisherKey");
        harness
            .get_by_label("Suggest canonical citation key")
            .click();
        harness.run();
        harness.get_by_label("Citation key pattern").focus();
        harness.step();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.step();
        harness
            .get_by_label("Citation key pattern")
            .type_text("kebabcase names year title(1)");
        harness.run();
        assert_eq!(harness.state().0.key, "example-2026-a");
        let dialog = &mut harness.state_mut().0;
        dialog.key_draft.pattern = KeyPattern::parse("invalid pattern");
        dialog.refresh_suggested_key();
        assert!(!dialog.review_key_ready());
        dialog.key_owner = KeyOwner::Manual;
        dialog.key = "Reviewed42".into();
        dialog.refresh_suggested_key();
        assert!(dialog.review_key_ready());
        assert_eq!(dialog.key, "Reviewed42");
    }

    #[test]
    fn citation_key_preferences_merge_and_roundtrip() {
        let defaults = AppSettings::default();
        assert!(defaults.citation_canonical_keys);
        let mut edited = defaults.clone();
        edited.citation_canonical_keys = false;
        let mut current = defaults.clone();
        current.citation_key_pattern = "kebabcase names(2) year title(1)".into();
        current.apply_edits(&defaults, edited);
        let persisted = serde_json::to_string(&current).unwrap();
        let loaded = crate::settings_json::parse(&persisted).unwrap();
        assert!(!loaded.citation_canonical_keys);
        assert_eq!(loaded.citation_key_pattern, current.citation_key_pattern);
    }

    #[test]
    fn review_without_a_bibliography_can_copy_but_cannot_import() {
        let mut dialog = fixture();
        dialog.destination.clear();
        dialog.phase = Phase::Review {
            snapshot: None,
            provider: "zbMATH BibTeX",
            papers: None,
        };
        let mut harness = harness(dialog);
        harness.run();
        assert!(
            harness
                .get_by_label("Import")
                .accesskit_node()
                .is_disabled()
        );
        harness.key_press(egui::Key::Enter);
        harness.step();
        assert_eq!(harness.state().1, None);
        harness.get_by_label("Copy BibTeX").click();
        harness.run();
        assert_eq!(harness.state().1, Some(Action::Copy));
    }

    #[test]
    fn reviewed_key_and_source_are_editable_while_footer_remains_visible() {
        let directory = tempfile::tempdir().unwrap();
        let mut dialog = fixture();
        dialog.phase = Phase::Review {
            snapshot: Some(Arc::new(
                BibliographySnapshot::read(&directory.path().join("references.bib")).unwrap(),
            )),
            provider: "Publisher BibTeX",
            papers: None,
        };
        let mut harness = harness(dialog);
        harness.run();
        harness.get_by_label("Citation key").focus();
        harness.step();
        assert!(harness.get_by_label("Citation key").is_focused());
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.step();
        harness
            .get_by_label("Citation key")
            .type_text("Reviewed2026");
        harness.run();
        assert_eq!(harness.state().0.key, "Reviewed2026");
        harness.get_by_label("BibTeX entry").focus();
        harness.step();
        assert!(harness.get_by_label("BibTeX entry").is_focused());
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.step();
        let edited = "@article{Reviewed2026, title={The edited title}}";
        harness.get_by_label("BibTeX entry").type_text(edited);
        harness.run();
        assert_eq!(harness.state().0.bibtex, edited);
        let import = harness.get_by_label("Import");
        assert!(
            import.rect().bottom() <= 330.0 && import.rect().top() > 250.0,
            "{:?}",
            import.rect()
        );
        harness.state_mut().1 = None;
        harness.get_by_label("Import").click();
        harness.step();
        assert_eq!(harness.state().1, Some(Action::Import));
        complete_fixture(&mut harness.state_mut().0, "Fixture2026", true);
        harness.run();
        harness.state_mut().1 = None;
        harness.get_by_label("Open bibliography").click();
        harness.step();
        assert_eq!(harness.state().1, Some(Action::Open));
        assert!(harness.get_by_label("Done").rect().bottom() <= 330.0);
    }

    #[test]
    fn review_keys_respect_focused_fields_and_controls() {
        let directory = tempfile::tempdir().unwrap();
        let mut dialog = fixture();
        dialog.phase = Phase::Review {
            snapshot: Some(Arc::new(
                BibliographySnapshot::read(&directory.path().join("references.bib")).unwrap(),
            )),
            provider: "Publisher BibTeX",
            papers: None,
        };
        dialog.key = "Key".into();
        let mut harness = harness(dialog);
        harness.run();
        harness.get_by_label("Citation key").focus();
        harness.step();
        harness.key_press(egui::Key::Backspace);
        harness.step();
        assert_eq!(harness.state().0.key, "Ke");
        assert_eq!(harness.state().1, None);

        harness.get_by_label("BibTeX entry").focus();
        harness.step();
        let mut edited = harness.state().0.bibtex.clone();
        edited.push('\n');
        harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Enter);
        harness.step();
        assert_eq!(harness.state().0.bibtex, edited);
        assert_eq!(harness.state().1, None);

        harness.key_press(egui::Key::Enter);
        harness.step();
        assert_eq!(harness.state().0.bibtex, edited);
        assert_eq!(harness.state().1, Some(Action::Import));

        harness.state_mut().1 = None;
        harness.get_by_label("Back").focus();
        harness.step();
        assert!(harness.get_by_label("Back").is_focused());
        harness.key_press(egui::Key::Enter);
        harness.step();
        assert_eq!(harness.state().1, Some(Action::Back));
    }

    #[test]
    fn citation_respects_rebound_actions_and_does_not_use_unbound_defaults() {
        let mut settings = AppSettings::default();
        for (action, chord) in [
            (ShortcutAction::AcceptDialog, "Primary+Enter"),
            (ShortcutAction::CancelDialog, "Primary+Escape"),
            (ShortcutAction::BackDialog, "Alt+Backspace"),
        ] {
            settings
                .shortcut_overrides
                .set(action, Some(ShortcutChord::parse(chord).unwrap()));
        }
        let mut harness = harness_with_shortcuts(fixture(), settings.effective_shortcuts());
        harness.run();
        for key in [egui::Key::Enter, egui::Key::Escape] {
            harness.key_press(key);
            harness.step();
            assert_eq!(harness.state().1, None);
        }
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Enter);
        harness.step();
        assert_eq!(harness.state().1, Some(Action::Submit));

        harness.state_mut().0.phase = Phase::Results(Vec::new().into());
        harness.state_mut().1 = None;
        harness.run();
        harness.key_press(egui::Key::Backspace);
        harness.step();
        assert_eq!(harness.state().1, None);
        harness.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Backspace);
        harness.step();
        assert_eq!(harness.state().1, Some(Action::Back));
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Escape);
        harness.step();
        assert_eq!(harness.state().1, Some(Action::Close));
    }

    #[test]
    fn accepting_composed_search_text_does_not_submit_the_citation() {
        let mut harness = harness(fixture());
        harness.run();
        harness
            .get_by_label("Title, author, keywords, DOI, or paper link")
            .focus();
        harness.run();
        harness.event(egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "日本".into(),
            active_range_chars: None,
        }));
        harness.step();
        harness.key_press(egui::Key::Enter);
        harness.step();
        assert_eq!(harness.state().1, None);

        // The harness advances one frame per queued event. Put the IME
        // commit in raw input so it shares the Enter key-down frame.
        harness
            .input_mut()
            .events
            .push(egui::Event::Ime(egui::ImeEvent::Commit("日本".into())));
        harness.key_press(egui::Key::Enter);
        harness.step();
        assert_eq!(harness.state().1, None);
        harness.key_press(egui::Key::Enter);
        harness.step();
        assert_eq!(harness.state().1, Some(Action::Submit));
    }

    #[test]
    fn typst_citation_keys_preserve_punctuation_that_bare_references_trim_or_reject() {
        assert_eq!(
            citation_text(DocumentKind::Typst, "Smith2026"),
            "@Smith2026"
        );
        for key in ["Smith2026.", "Smith2026:", "Smith+2026", "Smith2026+"] {
            citation_import::validate_key(key).unwrap();
            let citation = citation_text(DocumentKind::Typst, key);
            assert_eq!(citation, format!("#cite(label(\"{key}\"))"));
            assert!(
                typst_syntax::Source::detached(citation)
                    .root()
                    .errors_and_warnings()
                    .0
                    .is_empty()
            );
            assert_eq!(
                citation_text(DocumentKind::Tex, key),
                format!("\\cite{{{key}}}")
            );
        }
    }

    #[test]
    fn closing_citation_cancels_pending_work_and_does_not_change_the_source() {
        let context = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
        app.begin_citation(&context);
        let cancel = Arc::<AtomicBool>::default();
        let (release, released) = std::sync::mpsc::channel();
        let mut job = LatestJob::<Loaded>::default();
        job.start("controlled citation lookup", move || {
            released.recv().unwrap();
            Err("cancelled test lookup".into())
        })
        .unwrap();
        app.citation.as_mut().unwrap().phase = Phase::LookingUp {
            task: Task {
                job,
                cancel: cancel.clone(),
            },
            papers: None,
        };
        let key = app.document().key();
        app.close_citation(&context);
        assert!(cancel.load(Ordering::Acquire));
        release.send(()).unwrap();
        assert_eq!(app.document().key(), key);
        assert!(app.citation.is_none());
    }

    #[test]
    fn bibliography_import_opens_without_an_editable_source_target() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        for kind in [None, Some(DocumentKind::Pdf), Some(DocumentKind::Image)] {
            let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
            if let Some(kind) = kind {
                app.document_mut().replace_loaded_unprojected(
                    String::new(),
                    directory.path().join("asset"),
                    kind,
                    None,
                );
            } else {
                app.tabs = app.tabs.empty_after();
            }
            let before = app.document().key();
            let path = app.document().path().clone();
            app.begin_citation(&context);
            let dialog = app.citation.as_ref().expect("bibliography import opens");
            assert!(dialog.target.is_none());
            assert!(!dialog.insert);
            app.close_citation(&context);

            // The normal command route must also treat this as a tool dialog,
            // rather than reject it as an immediate edit to the source page.
            app.execute_app_command(AppCommand::ImportCitation, &context, None);
            let dialog = app
                .citation
                .as_ref()
                .expect("Import Citation command opens");
            assert!(dialog.target.is_none());
            assert!(!dialog.insert);
            assert_eq!(app.document().key(), before);
            assert_eq!(app.document().path(), &path);
            assert_eq!(app.document().source(), "");
            assert!(!app.document().is_dirty());
            app.close_citation(&context);

            app.begin_latexdiff(&context);
            assert!(app.source_edit_locked());
            app.begin_citation(&context);
            assert!(
                app.citation.is_none(),
                "another tool retains its modal ownership"
            );
            assert!(app.latexdiff.is_some());
            app.close_latexdiff(&context);
            let key = app.document().key();
            app.document_workflow
                .begin_save(key, crate::workflow::SaveDomain::Local)
                .unwrap();
            app.begin_citation(&context);
            assert!(app.citation.is_none(), "an admitted save retains ownership");
        }
    }

    #[test]
    fn imported_citation_rejects_a_non_source_insertion_target() {
        let directory = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        for kind in [DocumentKind::Pdf, DocumentKind::Image, DocumentKind::Text] {
            let mut app = EditorApp::dormant_for_tests(&context, directory.path().into());
            app.document_mut().replace_loaded_unprojected(
                String::new(),
                directory.path().join("asset"),
                kind,
                None,
            );
            let before = app.document().key();
            let target = Target {
                key: before,
                cursor: CCursorRange::default(),
                kind,
            };
            assert!(app.insert_imported_citation(&target, "Paper2026").is_err());
            assert_eq!(app.document().key(), before);
            assert_eq!(app.document().source(), "");
            assert!(!app.document().is_dirty());
        }
    }

    #[test]
    fn bibliography_inference_uses_project_declarations() {
        let directory = Path::new("/project");
        for (source, kind, expected) in [
            ("\\bibliography{refs,other}", DocumentKind::Tex, "refs.bib"),
            (
                "\\addbibresource[location=local]{bib/papers.bib}",
                DocumentKind::Tex,
                "bib/papers.bib",
            ),
            (
                "#bibliography(\"works.bib\")",
                DocumentKind::Typst,
                "works.bib",
            ),
            (
                "% \\bibliography{ignore}\nHello",
                DocumentKind::Tex,
                "references.bib",
            ),
        ] {
            assert_eq!(
                suggested_bibliography(source, kind, directory, &[]),
                directory.join(expected)
            );
        }
    }

    #[test]
    fn citation_import_in_a_subfile_uses_its_projects_bibliography_without_saving() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        let child = root.path().join("chapters/one.tex");
        let bibliography = root.path().join("bibliography/project.bib");
        app.document_mut().replace_loaded_unprojected(
            "% !TeX root = ../main.tex\n\\section{Child}".into(),
            child,
            DocumentKind::Tex,
            None,
        );
        app.project_index.subfiles.push(bibliography.clone());
        let before = app.document().key();
        app.begin_citation(&context);
        assert_eq!(
            app.citation.as_ref().unwrap().destination,
            bibliography.to_string_lossy()
        );
        assert_eq!(app.document().key(), before);
        assert!(
            !bibliography.exists(),
            "opening the review must not create a database"
        );
    }

    #[test]
    fn citation_import_uses_the_current_bibliography_before_inherited_databases() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        let current = root.path().join("selected.bib");
        app.document_mut().replace_loaded_unprojected(
            "% bibliography".into(),
            current.clone(),
            DocumentKind::Text,
            None,
        );
        app.project_index
            .subfiles
            .push(root.path().join("other.bib"));
        app.begin_citation(&context);
        assert_eq!(
            app.citation.as_ref().unwrap().destination,
            current.to_string_lossy()
        );
        assert!(app.citation.as_ref().unwrap().target.is_none());
    }
    #[test]
    fn insertion_is_bound_to_document_and_one_undo_transaction() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        app.document_mut().replace_loaded_unprojected(
            "See here.".into(),
            root.path().join("paper.tex"),
            DocumentKind::Tex,
            None,
        );
        let target = Target {
            key: app.document().key(),
            cursor: CCursorRange::two(CCursor::new(4), CCursor::new(8)),
            kind: DocumentKind::Tex,
        };
        app.insert_imported_citation(&target, "Tao2026").unwrap();
        assert_eq!(app.document().source(), "See \\cite{Tao2026}.");
        assert_eq!(
            app.pending_editor_selection,
            Some(EditorSelection::PreserveFocus(4..18)),
            "insertion must leave keyboard focus in the citation review"
        );
        assert!(app.insert_imported_citation(&target, "other").is_err());
        app.execute_app_command(AppCommand::Undo, &context, None);
        assert_eq!(app.document().source(), "See here.");
        assert_eq!(citation_text(DocumentKind::Typst, "Tao2026"), "@Tao2026");
    }
    #[test]
    fn typst_insertion_before_text_cannot_extend_the_citation_key() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        app.document_mut().replace_loaded_unprojected(
            "See more".into(),
            root.path().join("paper.typ"),
            DocumentKind::Typst,
            None,
        );
        let target = Target {
            key: app.document().key(),
            cursor: CCursorRange::one(CCursor::new(4)),
            kind: DocumentKind::Typst,
        };
        app.insert_imported_citation(&target, "Tao2026").unwrap();
        assert_eq!(app.document().source(), "See #cite(label(\"Tao2026\"))more");
    }

    #[test]
    fn modal_owns_parent_commands_and_closes_without_source_edits() {
        let root = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, root.path().into());
        app.document_mut().replace_loaded_unprojected(
            "untouched".into(),
            root.path().join("paper.typ"),
            DocumentKind::Typst,
            None,
        );
        app.begin_citation(&context);
        assert!(app.document_flow_busy());
        app.execute_app_command(AppCommand::New, &context, None);
        app.execute_app_command(AppCommand::ToggleComment, &context, None);
        assert_eq!(app.document().source(), "untouched");
        app.execute_app_command(AppCommand::CloseTab, &context, None);
        assert!(app.citation.is_none());
    }
    #[test]
    #[ignore = "captures fresh compact integration framebuffers for visual review"]
    #[cfg(target_os = "macos")]
    fn integration_modal_framebuffer_review() {
        let directory = tempfile::tempdir().unwrap();
        for dark in [false, true] {
            for scene in [
                "texdoc-results",
                "citation-lookup",
                "citation-review",
                "citation-success",
            ] {
                let context = egui::Context::default();
                theme::configure_test_fonts(&context);
                let palette = crate::builtin_themes::find(if dark {
                    "catppuccin-mocha"
                } else {
                    "catppuccin-latte"
                })
                .unwrap();
                theme::set_imported_palette(&context, Some((dark, palette.palette)));
                theme::configure_styles(&context);
                context.set_theme(if dark {
                    egui::Theme::Dark
                } else {
                    egui::Theme::Light
                });
                let mut dialog = fixture();
                dialog.destination = "/project/bibliography/references.bib".into();
                dialog.target = Some(Target {
                    key: DocumentSession::new(
                        tiptoptyp_core::document::WindowSessionId::new(0),
                        "",
                        DocumentKind::Typst,
                    )
                    .key(),
                    cursor: CCursorRange::default(),
                    kind: DocumentKind::Typst,
                });
                dialog.insert = true;
                if scene != "citation-lookup" {
                    dialog.phase = Phase::Review {
                        snapshot: Some(Arc::new(
                            BibliographySnapshot::read(&directory.path().join("references.bib"))
                                .unwrap(),
                        )),
                        provider: "Publisher BibTeX",
                        papers: None,
                    };
                }
                if scene == "citation-success" {
                    complete_fixture(&mut dialog, "Fixture2026", true);
                }
                let shortcuts = AppSettings::default().effective_shortcuts();
                let mut framebuffer = crate::test_framebuffer::Framebuffer::new([900, 580]);
                let destination = PathBuf::from(format!(
                    ".tiptoptyp/screenshots/agent-review/integrations/{}-{scene}.png",
                    if dark { "dark" } else { "light" }
                ));
                std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
                for frame in 0..4 {
                    let output = context.run_ui(egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0,580.0))),
                        time:Some(frame as f64 / 60.0), ..Default::default()
                    }, |ui| {
                        ui.painter().rect_filled(ui.max_rect(), 0.0, ui.visuals().panel_fill);
                        egui::Area::new(egui::Id::new("integration-review-card")).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ui.ctx(), |ui| {
                            theme::dialog_card_frame(ui.style()).show(ui, |ui| {
                                let texdoc = scene == "texdoc-results";
                                ui.set_width(if texdoc {620.0} else {700.0});
                                ui.set_height(if texdoc {390.0} else {430.0});
                                if texdoc { super::super::tex_documentation::show_framebuffer_results(ui); }
                                else { let _ = show(ui, &mut dialog, &shortcuts); }
                            });
                        });
                    });
                    framebuffer.render(
                        &context,
                        output,
                        (frame == 3).then_some(destination.as_path()),
                    );
                }
                assert!(destination.metadata().unwrap().len() > 1000);
            }
        }
    }
}
