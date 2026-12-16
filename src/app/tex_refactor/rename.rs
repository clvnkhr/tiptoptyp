//! A project rename stages one reviewed, immutable edit per affected source tab.
//! Disk writes remain owned by each document's normal save transaction.
use super::*;
use crate::{
    citation_import::bibtex,
    editor_features::tex_targets::{self, KeyKind},
    worker::{LatestJob, LatestJobPoll},
};
use std::{
    io::Read,
    sync::atomic::{AtomicBool, Ordering},
};

const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_PROJECT_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Label,
    Citation,
}

#[derive(Clone, Debug)]
pub(super) struct Symbol {
    pub(super) kind: Kind,
    pub(super) key: String,
}

impl Kind {
    fn owns(self, kind: KeyKind) -> bool {
        match self {
            Self::Label => matches!(kind, KeyKind::Label | KeyKind::Reference),
            Self::Citation => kind == KeyKind::Citation,
        }
    }

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Label => "Rename LaTeX label",
            Self::Citation => "Rename citation key",
        }
    }
}

pub(super) fn symbol_at(source: &str, caret: usize, bibliography: bool) -> Option<Symbol> {
    if source.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    if bibliography {
        let keys = bibtex::key_spans(source).ok()?;
        let key = keys
            .iter()
            .find(|key| key.bytes.contains(&caret))
            .or_else(|| {
                keys.iter().find(|key| {
                    key.declaration && key.entry.start <= caret && caret == key.bytes.end
                })
            })?;
        return Some(Symbol {
            kind: Kind::Citation,
            key: source[key.bytes.clone()].to_owned(),
        });
    }
    let keys = tex_targets::rename_keys(source);
    let at = keys
        .iter()
        .find(|key| key.bytes.start <= caret && caret <= key.bytes.end)
        .or_else(|| {
            let mut commands = keys.iter().filter(|key| key.command.contains(&caret));
            let first = commands.next()?;
            commands
                .all(|key| {
                    key.kind == first.kind
                        && source[key.bytes.clone()] == source[first.bytes.clone()]
                })
                .then_some(first)
        })?;
    Some(Symbol {
        kind: if at.kind == KeyKind::Citation {
            Kind::Citation
        } else {
            Kind::Label
        },
        key: source[at.bytes.clone()].to_owned(),
    })
}

#[derive(Clone)]
struct OpenFile {
    tab: u64,
    document: DocumentKey,
    source: Arc<str>,
}

struct Input {
    root: PathBuf,
    entry: Option<PathBuf>,
    directory: PathBuf,
    active: PathBuf,
    open: BTreeMap<PathBuf, OpenFile>,
}

#[derive(Clone, Copy)]
enum Origin {
    Buffer { tab: u64, document: DocumentKey },
    Disk { fingerprint: u64 },
}

struct Guard {
    path: PathBuf,
    origin: Origin,
}

pub(in crate::app) struct Change {
    pub(in crate::app) path: PathBuf,
    pub(in crate::app) before: Arc<str>,
    pub(in crate::app) after: String,
    pub(in crate::app) count: usize,
    pub(in crate::app) new_key_bytes: Range<usize>,
    pub(in crate::app) tab: Option<u64>,
}

pub(super) struct Proposal {
    pub(super) symbol: Symbol,
    pub(super) new_key: String,
    pub(super) changes: Vec<Change>,
    guards: Vec<Guard>,
    workspace: PathBuf,
}

pub(in crate::app) struct Scanning {
    pub(super) draft: Draft,
    cancel: Arc<AtomicBool>,
    job: LatestJob<Proposal>,
}

impl Drop for Scanning {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl Scanning {
    pub(super) fn start(
        app: &EditorApp,
        draft: Draft,
        symbol: Symbol,
        context: &egui::Context,
    ) -> Result<Self, Box<(Draft, String)>> {
        let result = Input::capture(app, &draft.target).and_then(|input| {
            let new_key = draft.declaration.clone();
            check_key(&symbol, &new_key)?;
            let cancel = Arc::new(AtomicBool::new(false));
            let cancelled = cancel.clone();
            let mut job = LatestJob::default();
            job.start_and_repaint("Rename TeX reference", context, move || {
                input.propose(symbol, new_key, || cancelled.load(Ordering::Acquire))
            })?;
            Ok((cancel, job))
        });
        match result {
            Ok((cancel, job)) => Ok(Self { draft, cancel, job }),
            Err(error) => Err(Box::new((draft, error))),
        }
    }

    pub(super) fn poll(&mut self) -> LatestJobPoll<Proposal> {
        self.job.poll()
    }
}

fn check_key(symbol: &Symbol, new_key: &str) -> Result<(), String> {
    if symbol.key == new_key {
        return Err("Enter a different key.".into());
    }
    match symbol.kind {
        Kind::Citation => bibtex::validate_key(new_key),
        Kind::Label if new_key != "*" && crate::tex::labels::literal_key(new_key) => Ok(()),
        Kind::Label => Err("Use a literal label key without spaces, commas, or TeX markup.".into()),
    }
}

impl Input {
    fn capture(app: &EditorApp, target: &Target) -> Result<Self, String> {
        let root = canonical_or_absolute(&app.workspace_root);
        let active = app.document().path().clone().unwrap_or_else(|| {
            if app.current_is_preview_document() {
                app.preview_document_path()
            } else {
                app.untitled_tab_path(target.tab)
            }
        });
        if !active.starts_with(&root) || !app.working_source_available(&active) {
            return Err("Open an editable TeX project to rename its references.".into());
        }
        let entry =
            (app.preview_document_kind() == DocumentKind::Tex).then(|| app.preview_document_path());
        let mut open = BTreeMap::new();
        for tab in app.tabs.ids() {
            let Some(document) = app.document_for_tab(tab) else {
                continue;
            };
            let path = if tab == target.tab {
                active.clone()
            } else {
                let Some(path) = document.path().clone() else {
                    continue;
                };
                path
            };
            if !path.starts_with(&root) || !project_source(&path) {
                continue;
            }
            if document.config().is_some() {
                return Err("Close projected source tabs before renaming TeX keys.".into());
            }
            open.insert(
                path,
                OpenFile {
                    tab,
                    document: document.key(),
                    source: document.snapshot().shared_source(),
                },
            );
        }
        Ok(Self {
            root,
            entry,
            directory: app.preview_source_directory(),
            active,
            open,
        })
    }

    fn project_index(
        &self,
        cancelled: &impl Fn() -> bool,
    ) -> Result<crate::project_index::ProjectIndex, String> {
        let overrides = self
            .open
            .iter()
            .map(|(path, file)| (path.clone(), file.source.to_string()))
            .collect();
        let analyze = |path: &Path, dir: &Path| {
            crate::project_index::analyze_project_cancellable(
                &self.root, path, dir, &overrides, cancelled,
            )
            .ok_or_else(|| "The rename was cancelled.".to_owned())
        };
        let contains_active = |index: &crate::project_index::ProjectIndex| {
            index.tex_entry.as_ref() == Some(&self.active) || index.subfiles.contains(&self.active)
        };
        if let Some(entry) = &self.entry {
            let index = analyze(entry, &self.directory)?;
            if contains_active(&index) {
                return Ok(index);
            }
        }
        if crate::document::is_tex_path(&self.active) {
            // A selected subfile may reach its parent through a TeX magic root.
            return analyze(&self.active, self.active.parent().unwrap_or(&self.root));
        }
        // A bibliography opened on its own can still identify a single
        // top-level paper. A shared .bib requires the user to select a project.
        let candidates: Vec<_> = fs::read_dir(&self.root)
            .map_err(|error| format!("Could not read the TeX workspace: {error}"))?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| crate::document::is_tex_path(path) && path.parent() == Some(&self.root))
            .take(17)
            .collect();
        if candidates.len() <= 16 {
            let mut matches = Vec::new();
            for path in &candidates {
                let index = analyze(path, &self.root)?;
                if contains_active(&index) {
                    matches.push(index);
                }
                if matches.len() > 1 {
                    break;
                }
            }
            if let [index] = matches.as_mut_slice() {
                return Ok(std::mem::take(index));
            }
        }
        Err(
            "Choose the TeX project entry for preview, then rename the key from this bibliography."
                .into(),
        )
    }

    fn propose(
        self,
        symbol: Symbol,
        new_key: String,
        cancelled: impl Fn() -> bool,
    ) -> Result<Proposal, String> {
        check_key(&symbol, &new_key)?;
        let index = self.project_index(&cancelled)?;
        if let Some(warning) = index.warning() {
            return Err(format!(
                "The TeX project's files could not all be read. {warning}"
            ));
        }
        let files: std::collections::BTreeSet<_> = index
            .subfiles
            .into_iter()
            .chain(index.tex_entry)
            .chain([self.active.clone()])
            .filter(|path| project_source(path))
            .collect();
        let mut guards = Vec::new();
        let mut changes = Vec::new();
        let mut declarations = 0;
        let mut total = 0_usize;
        for path in files {
            if cancelled() {
                return Err("The rename was cancelled.".into());
            }
            if !path.starts_with(&self.root) {
                return Err("A TeX dependency is outside this workspace.".into());
            }
            let (before, origin) = if let Some(file) = self.open.get(&path) {
                (
                    file.source.clone(),
                    Origin::Buffer {
                        tab: file.tab,
                        document: file.document,
                    },
                )
            } else {
                let text = read_source(&path)?;
                let hash = fingerprint(text.as_bytes());
                (Arc::<str>::from(text), Origin::Disk { fingerprint: hash })
            };
            total = total.saturating_add(before.len());
            if before.len() as u64 > MAX_FILE_BYTES || total > MAX_PROJECT_BYTES {
                return Err("The project exceeds the size limit for a reference rename.".into());
            }
            let bibliography = crate::document::is_bib_path(&path);
            let keys: Vec<_> = if bibliography {
                if symbol.kind == Kind::Citation {
                    bibtex::key_spans(&before)
                        .map_err(|error| format!("{}: {error}", path.display()))?
                        .into_iter()
                        .map(|key| (key.bytes, key.declaration))
                        .collect()
                } else {
                    Vec::new()
                }
            } else {
                tex_targets::rename_keys(&before)
                    .into_iter()
                    .filter(|key| symbol.kind.owns(key.kind))
                    .map(|key| (key.bytes, key.kind == KeyKind::Label))
                    .collect()
            };
            guards.push(Guard {
                path: path.clone(),
                origin,
            });
            let mut replacing = Vec::new();
            for (bytes, declaration) in keys {
                let key = &before[bytes.clone()];
                if key == new_key {
                    return Err(format!(
                        "The key {new_key} already occurs in {}.",
                        path.strip_prefix(&self.root).unwrap_or(&path).display()
                    ));
                }
                if key == symbol.key {
                    declarations += usize::from(declaration);
                    replacing.push(bytes);
                }
            }
            if replacing.is_empty() {
                continue;
            }
            replacing.sort_unstable_by_key(|range| range.start);
            replacing.dedup();
            let first = replacing[0].start;
            let mut after = before.to_string();
            let mut previous = before.len();
            for range in replacing.iter().rev() {
                if range.end > previous {
                    return Err("The project contains overlapping reference keys.".into());
                }
                previous = range.start;
                after.replace_range(range.clone(), &new_key);
            }
            changes.push(Change {
                path,
                before,
                after,
                count: replacing.len(),
                new_key_bytes: first..first + new_key.len(),
                tab: match origin {
                    Origin::Buffer { tab, .. } => Some(tab),
                    Origin::Disk { .. } => None,
                },
            });
        }
        if declarations != 1 {
            let problem = if declarations == 0 {
                "No declaration"
            } else {
                "More than one declaration"
            };
            return Err(format!(
                "{problem} of {} was found in the TeX project.",
                symbol.key
            ));
        }
        if !changes.iter().any(|change| change.path == self.active) {
            return Err("The source key changed. Reopen the rename action.".into());
        }
        Ok(Proposal {
            symbol,
            new_key,
            changes,
            guards,
            workspace: self.root,
        })
    }
}

fn project_source(path: &Path) -> bool {
    crate::document::is_tex_path(path) || crate::document::is_bib_path(path)
}

fn read_source(path: &Path) -> Result<String, String> {
    let read = || -> std::io::Result<String> {
        let file = fs::File::open(path)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES {
            return Err(std::io::Error::other(
                "not a regular source file within the size limit",
            ));
        }
        let mut source = String::new();
        file.take(MAX_FILE_BYTES + 1).read_to_string(&mut source)?;
        if source.len() as u64 > MAX_FILE_BYTES {
            return Err(std::io::Error::other("file grew beyond the size limit"));
        }
        Ok(source)
    };
    read().map_err(|error| format!("Could not read {}: {error}", path.display()))
}

impl Proposal {
    pub(super) fn validate(&self, app: &EditorApp) -> Result<(), String> {
        if self.workspace != canonical_or_absolute(&app.workspace_root) {
            return Err("The workspace changed. Reopen the rename action.".into());
        }
        for guard in &self.guards {
            let valid = match guard.origin {
                Origin::Buffer { tab, document } => app
                    .document_for_tab(tab)
                    .is_some_and(|value| value.key() == document),
                Origin::Disk {
                    fingerprint: expected,
                } => {
                    app.source_tab_for_path(&guard.path).is_none()
                        && guard
                            .path
                            .canonicalize()
                            .is_ok_and(|path| path == guard.path)
                        && read_source(&guard.path)
                            .is_ok_and(|source| fingerprint(source.as_bytes()) == expected)
                }
            };
            if !valid || !app.working_source_available(&guard.path) {
                return Err(format!(
                    "{} changed. Reopen the rename action.",
                    guard.path.display()
                ));
            }
        }
        Ok(())
    }
}

pub(in crate::app) struct Review {
    pub(super) target: Target,
    pub(super) proposal: Proposal,
    selected: usize,
    diff: DocumentDiff,
    presentation: Presentation,
}

impl Review {
    pub(super) fn new(target: Target, proposal: Proposal) -> Self {
        let selected = proposal
            .changes
            .iter()
            .position(|change| change.tab == Some(target.tab))
            .unwrap_or(0);
        let change = &proposal.changes[selected];
        let diff = review_diff(&change.before, &change.after);
        Self {
            target,
            proposal,
            selected,
            diff,
            presentation: Presentation::AwaitingFirstPaint,
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, settings: &AppSettings, height: f32) {
        let count = self
            .proposal
            .changes
            .iter()
            .map(|change| change.count)
            .sum::<usize>();
        ui.strong(format!(
            "{} → {}",
            self.proposal.symbol.key, self.proposal.new_key
        ));
        ui.label(format!(
            "{count} changes in {} files",
            self.proposal.changes.len()
        ));
        let name = |index: usize| {
            let path = &self.proposal.changes[index].path;
            path.strip_prefix(&self.proposal.workspace)
                .unwrap_or(path)
                .display()
                .to_string()
        };
        let previous = self.selected;
        egui::ComboBox::from_id_salt("rename-review-file")
            .selected_text(name(self.selected))
            .show_ui(ui, |ui| {
                for index in 0..self.proposal.changes.len() {
                    ui.selectable_value(&mut self.selected, index, name(index));
                }
            });
        let change = &self.proposal.changes[self.selected];
        if previous != self.selected {
            self.diff = review_diff(&change.before, &change.after);
            self.presentation = Presentation::AwaitingFirstPaint;
        }
        liquid::comparison_headers(ui, settings.git_diff_style);
        ui.allocate_ui(
            Vec2::new(ui.available_width(), (height - 240.0).clamp(40.0, 480.0)),
            |ui| {
                let id = viewport_scoped_id(ui.ctx(), "reference-rename-diff");
                if matches!(self.presentation, Presentation::AwaitingFirstPaint) {
                    full_view::reset_comparison_scroll(ui, id);
                    self.presentation = Presentation::Presented;
                }
                full_view::show_styled_comparison(ui, &self.diff, id, &change.path, settings);
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: &str = r"\documentclass{article}
\addbibresource{references.bib}
\begin{document}
\label{thm:a}
\autocite[][7]{smith, jones}
\input{included}
\end{document}
";
    const BIB: &str = r"@article{smith, title={First paper}, year={2025}}
@article{jones, title={Second paper}, crossref={smith}}
";
    const SUB: &str = r"See \eqref{thm:a} and \cref{thm:a, thm:b}.
\nocite{smith}
% \cite{smith}; \label{thm:a}
\verb|\cite{smith}\ref{thm:a}|
";

    fn fixture() -> (tempfile::TempDir, Input) {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let main = root.join("main.tex");
        fs::write(&main, MAIN).unwrap();
        fs::write(root.join("included.tex"), SUB).unwrap();
        fs::write(root.join("references.bib"), BIB).unwrap();
        (
            temporary,
            Input {
                entry: Some(main.clone()),
                active: main,
                directory: root.clone(),
                root,
                open: BTreeMap::new(),
            },
        )
    }

    fn key(kind: Kind, key: &str) -> Symbol {
        Symbol {
            kind,
            key: key.to_owned(),
        }
    }

    #[test]
    fn citation_rename_rekeys_declaration_uses_and_bib_cross_references() {
        let (_project, input) = fixture();
        let plan = input
            .propose(key(Kind::Citation, "smith"), "smith2025".into(), || false)
            .unwrap();
        let changed = |file: &str| {
            plan.changes
                .iter()
                .find(|change| change.path.ends_with(file))
                .unwrap()
        };
        assert!(
            changed("main.tex")
                .after
                .contains(r"\autocite[][7]{smith2025, jones}")
        );
        assert_eq!(
            changed("included.tex").after,
            SUB.replace(r"\nocite{smith}", r"\nocite{smith2025}")
        );
        assert_eq!(
            changed("references.bib").after,
            BIB.replace("smith", "smith2025")
        );
        assert_eq!(
            plan.changes
                .iter()
                .map(|change| change.count)
                .sum::<usize>(),
            4
        );
    }

    #[test]
    fn label_rename_matches_exact_keys_in_supported_reference_lists() {
        let (_project, input) = fixture();
        let plan = input
            .propose(key(Kind::Label, "thm:a"), "eq:result".into(), || false)
            .unwrap();
        assert_eq!(plan.changes.len(), 2);
        let sub = plan
            .changes
            .iter()
            .find(|change| change.path.ends_with("included.tex"))
            .unwrap();
        assert_eq!(
            sub.after,
            SUB.replace(r"\eqref{thm:a}", r"\eqref{eq:result}")
                .replace(r"\cref{thm:a,", r"\cref{eq:result,")
        );
    }

    #[test]
    fn collision_or_duplicate_declaration_rejects_the_whole_proposal() {
        let (_project, input) = fixture();
        let error = input
            .propose(key(Kind::Citation, "smith"), "jones".into(), || false)
            .err()
            .unwrap();
        assert!(error.contains("already occurs"));
        let (_project, input) = fixture();
        fs::write(input.root.join("included.tex"), r"\label{thm:a}").unwrap();
        let error = input
            .propose(key(Kind::Label, "thm:a"), "thm:new".into(), || false)
            .err()
            .unwrap();
        assert!(error.contains("More than one declaration"));
    }

    #[test]
    fn opening_only_the_bibliography_resolves_a_single_top_level_paper() {
        let (_project, mut input) = fixture();
        input.entry = None;
        input.active = input.root.join("references.bib");
        let plan = input
            .propose(key(Kind::Citation, "smith"), "smith2025".into(), || false)
            .unwrap();
        assert!(
            plan.changes
                .iter()
                .any(|change| change.path.ends_with("main.tex"))
        );
        assert!(
            plan.changes
                .iter()
                .any(|change| change.path.ends_with("references.bib"))
        );
    }

    #[test]
    fn right_click_targets_literal_keys_in_citations_and_bib_entries() {
        let source = r"\cites[see]{first}[p. 6]{second} \citep{third} % \cite{ignored}";
        let symbol = |key: &str| symbol_at(source, source.find(key).unwrap(), false);
        assert_eq!(symbol("second").unwrap().key, "second");
        assert_eq!(symbol("citep").unwrap().key, "third");
        assert!(symbol("cites").is_none());
        assert!(symbol("ignored").is_none());
        assert_eq!(
            symbol_at(BIB, BIB.find("smith").unwrap(), true)
                .unwrap()
                .key,
            "smith"
        );
    }

    #[test]
    fn rename_review_opens_all_affected_buffers_and_refuses_changed_disk_files() {
        let (_project, input) = fixture();
        let context = egui::Context::default();
        let mut app = EditorApp::dormant_for_tests(&context, input.root.clone());
        app.settings.auto_save = false;
        app.document_mut().replace_loaded_unprojected(
            MAIN.into(),
            input.active.clone(),
            DocumentKind::Tex,
            Some(fingerprint(MAIN.as_bytes())),
        );
        let at = MAIN.find("smith").unwrap();
        let target = Target::at_cursor(&app, at, CCursorRange::one(CCursor::new(at))).unwrap();
        let prepare = |app: &mut EditorApp| {
            app.begin_tex_refactor(target.clone(), Operation::RenameCitation, &context);
            let State::Naming(draft) = &mut app.tex_refactor else {
                panic!("rename name input")
            };
            draft.declaration = "smith2025".into();
            app.preview_tex_refactor(&context);
            let State::ScanningRename(scan) = &mut app.tex_refactor else {
                panic!("preview worker")
            };
            scan.job.wait_until_ready_for_test().unwrap();
            app.update_tex_refactor();
            assert!(matches!(app.tex_refactor, State::ReviewingRename(_)));
        };
        prepare(&mut app);
        let included = input.root.join("included.tex");
        fs::write(&included, SUB.replace("See", "Changed")).unwrap();
        assert!(app.accept_reference_rename(&context).is_err());
        assert_eq!(app.document().source(), MAIN);
        assert_eq!(app.tabs.len(), 1);

        app.tex_refactor = State::Closed;
        fs::write(&included, SUB).unwrap();
        prepare(&mut app);
        app.accept_reference_rename(&context).unwrap();
        assert_eq!(app.tabs.len(), 3);
        assert!(app.document().source().contains("smith2025, jones"));
        app.document_mut()
            .history_step(false, CCursorRange::default())
            .unwrap();
        assert_eq!(app.document().source(), MAIN);
        assert!(
            app.document_mut()
                .history_step(false, CCursorRange::default())
                .is_none()
        );
        let bibliography = app
            .source_tab_for_path(&input.root.join("references.bib"))
            .unwrap();
        let bibliography = app.document_for_tab(bibliography).unwrap();
        assert!(bibliography.is_dirty());
        assert!(bibliography.source().starts_with("@article{smith2025,"));
        assert_eq!(
            fs::read_to_string(input.root.join("references.bib")).unwrap(),
            BIB
        );
    }
}
