mod bibliography_summaries;
pub(crate) use bibliography_summaries::Citation;
mod magic;
mod tex;
mod tex_paths;
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs, io,
    path::{Component, Path, PathBuf},
    sync::Arc,
};
pub(crate) use tex_paths::{TexPathHint, TexPathHints};
use typst_syntax::{LinkedNode, Source, SyntaxKind, ast};

const MAX_PROJECT_FILES: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineEntry {
    pub path: PathBuf,
    pub line: usize,
    pub level: usize,
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolKind {
    Definition,
    Function,
}

impl SymbolKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Definition => "definition",
            Self::Function => "function",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolEntry {
    pub path: PathBuf,
    pub line: usize,
    pub name: String,
    pub kind: SymbolKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceEntry {
    pub path: PathBuf,
    pub line: usize,
    pub label: String,
    pub(crate) tex_kind: Option<crate::tex::labels::Kind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TexLabelDefinition {
    Unique(Option<crate::tex::labels::Kind>),
    Duplicate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DependencyKind {
    Import,
    Include,
    Bibliography,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnresolvedDependency {
    pub path: PathBuf,
    pub line: usize,
    pub kind: DependencyKind,
    pub expression: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexCompleteness {
    pub file_limit_reached: bool,
    pub unreadable_files: Vec<IndexReadFailure>,
    // Built once by the worker, not formatted during Explorer repainting.
    warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexReadFailure {
    pub path: PathBuf,
    pub kind: io::ErrorKind,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectIndex {
    pub outline: Vec<OutlineEntry>,
    pub subfiles: Vec<PathBuf>,
    pub symbols: Vec<SymbolEntry>,
    pub packages: Vec<String>,
    pub tags: Vec<ReferenceEntry>,
    pub references: Vec<ReferenceEntry>,
    pub(crate) tex_entry: Option<PathBuf>,
    pub(crate) tex_macro_files: Arc<crate::tex::refactor::inputs::Files>,
    pub(crate) tex_mathtools: crate::tex::labels::MathtoolsOptions,
    pub(crate) tex_resolved_path_hints: Arc<HashMap<PathBuf, TexPathHints>>,
    pub(crate) tex_label_definitions: Arc<HashMap<String, TexLabelDefinition>>,
    pub(crate) tex_label_previews: BTreeMap<String, Option<Arc<str>>>,
    pub(crate) tex_citations: Arc<HashMap<String, Citation>>,
    pub(crate) tag_references: Option<Arc<HashMap<String, Vec<usize>>>>,
    /// Import/include expressions which require Typst evaluation. The indexer
    /// deliberately reports rather than follows them.
    pub unresolved_dependencies: Vec<UnresolvedDependency>,
    pub completeness: IndexCompleteness,
}

impl ProjectIndex {
    pub(crate) fn tex_depends_on_changed_path(&self, path: &Path) -> bool {
        crate::document::is_tex_path(path)
            || path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("bib"))
            || tex::is_graphic_path(path)
            || self
                .subfiles
                .binary_search_by(|entry| entry.as_path().cmp(path))
                .is_ok()
            || self
                .completeness
                .unreadable_files
                .iter()
                .any(|entry| entry.path == path)
    }

    pub(crate) fn tex_label_number<'a>(
        &self,
        labels: &'a crate::tex::labels::CompiledLabels,
        key: &str,
    ) -> Option<&'a str> {
        let kind = match self.tex_label_definitions.get(key) {
            Some(TexLabelDefinition::Unique(kind)) => *kind,
            Some(TexLabelDefinition::Duplicate) => return None,
            None => None,
        };
        labels
            .displayed(key, kind, self.tex_mathtools)
            .map(|label| label.number.as_str())
    }

    fn rebuild_tex_label_definitions(&mut self) {
        let mut definitions = HashMap::new();
        for tag in &self.tags {
            definitions
                .entry(tag.label.clone())
                .and_modify(|value| *value = TexLabelDefinition::Duplicate)
                .or_insert(TexLabelDefinition::Unique(tag.tex_kind));
        }
        self.tex_label_definitions = Arc::new(definitions);
    }

    pub(crate) fn tex_label_preview(&self, key: &str) -> Option<&Arc<str>> {
        self.tex_label_previews.get(key)?.as_ref()
    }

    pub(crate) fn reference_indexes_for_tag(&self, tag: &str) -> &[usize] {
        self.reference_indexes_for_label(tag_key(tag))
    }

    pub(crate) fn reference_indexes_for_label(&self, label: &str) -> &[usize] {
        self.tag_references
            .as_ref()
            .and_then(|uses| uses.get(label))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub(crate) fn rebuild_tag_references(&mut self, tex: bool) {
        let mut uses = HashMap::<String, Vec<usize>>::new();
        let tags: HashSet<_> = self.tags.iter().map(|tag| tag_key(&tag.label)).collect();
        for (index, reference) in self.references.iter().enumerate() {
            let label = reference.label.as_str();
            let key = if tex || tags.contains(label) {
                label
            } else {
                label.strip_prefix('@').unwrap_or(label)
            };
            uses.entry(key.to_owned()).or_default().push(index);
        }
        self.tag_references = (!uses.is_empty()).then(|| Arc::new(uses));
    }

    pub fn warning(&self) -> Option<&str> {
        self.completeness.warning.as_deref()
    }

    fn update_warning(&mut self) {
        let mut reasons = Vec::new();
        if self.completeness.file_limit_reached {
            reasons.push(format!("{MAX_PROJECT_FILES}-file limit reached"));
        }
        if !self.completeness.unreadable_files.is_empty() {
            reasons.push(format!(
                "unreadable files: {}",
                self.completeness.unreadable_files.len()
            ));
        }
        if !self.unresolved_dependencies.is_empty() {
            reasons.push(format!(
                "dynamic dependencies: {}",
                self.unresolved_dependencies.len()
            ));
        }
        self.completeness.warning = (!reasons.is_empty())
            .then(|| format!("Partial project index · {}", reasons.join(" · ")));
        if let Some(warning) = &mut self.completeness.warning {
            for dependency in self.unresolved_dependencies.iter().take(8) {
                warning.push_str(&format!(
                    "\n{}:{}: {}",
                    dependency.path.display(),
                    dependency.line,
                    dependency.expression.chars().take(240).collect::<String>()
                ));
            }
            if !self.unresolved_dependencies.is_empty() {
                if self.unresolved_dependencies.iter().any(|dependency| {
                    dependency
                        .path
                        .extension()
                        .is_some_and(|extension| !extension.eq_ignore_ascii_case("typ"))
                }) {
                    warning.push_str("\nExplorer follows literal TeX inputs and bibliography files inside the workspace, such as \\input{chapter} and \\bibliography{references}, without expanding macros. Computed, external, or conflicting import contexts are not indexed; compilation still resolves them. Entries from those files may be absent from Explorer.");
                } else {
                    warning.push_str("\nExplorer can follow literal paths, such as #include \"chapter.typ\", but cannot evaluate these expressions. Keep computed paths if intentional; compilation still resolves them. Entries from those files may be absent from Explorer.");
                }
            }
            for failure in self.completeness.unreadable_files.iter().take(8) {
                warning.push_str(&format!(
                    "\nCould not read {}: {}. Check that the file exists and is readable.",
                    failure.path.display(),
                    failure.kind
                ));
            }
        }
    }
}

/// Build a compact, deterministic index from one Typst or TeX entry point.
///
/// This walks Typst syntax or literal TeX commands without evaluating code or
/// downloading packages. Only literal local import/include paths are followed.
/// `overrides` lets the currently edited document participate before it is
/// saved to disk.
#[cfg(test)]
pub fn analyze_project(
    root: &Path,
    main: &Path,
    overrides: &BTreeMap<PathBuf, String>,
) -> ProjectIndex {
    analyze_project_cancellable(root, main, main.parent().unwrap_or(root), overrides, || {
        false
    })
    .unwrap_or_default()
}

pub(crate) fn analyze_project_cancellable(
    root: &Path,
    main: &Path,
    source_directory: &Path,
    overrides: &BTreeMap<PathBuf, String>,
    mut cancelled: impl FnMut() -> bool,
) -> Option<ProjectIndex> {
    if cancelled() {
        return None;
    }
    let mut paths = PathNormalizer::default();
    let root = paths.normalize(root);
    let mut main = paths.normalize(main);
    let tex = crate::document::is_tex_path(&main);
    if !main.starts_with(&root)
        || main
            .extension()
            .is_none_or(|extension| !extension.eq_ignore_ascii_case("typ") && !tex)
    {
        return Some(ProjectIndex::default());
    }

    let mut index = ProjectIndex::default();
    // Reverse so canonical aliases retain BTreeMap's first-match behavior.
    let overrides: HashMap<_, _> = overrides
        .iter()
        .rev()
        .map(|(path, source)| (paths.normalize(path), source.as_str()))
        .collect();
    let mut entry_source = None;
    let mut redirected = false;
    if tex {
        match magic::resolve(&root, &main, &overrides, &mut paths, &mut cancelled)? {
            Ok(entry) => {
                main = entry.path;
                entry_source = Some(entry.source);
                redirected = entry.redirected;
                index.unresolved_dependencies.extend(entry.unresolved);
            }
            Err(error) => {
                index.completeness.unreadable_files.push(IndexReadFailure {
                    path: main,
                    kind: error.kind(),
                });
                index.update_warning();
                return Some(index);
            }
        }
    }
    index.tex_entry = tex.then(|| main.clone());
    let mut visited = HashSet::new();
    let mut pending = vec![main.clone()];
    // Saved TeX entries compile beside their source; untitled entries compile
    // from their real workspace, not the virtual .tiptoptyp identity directory.
    // Match that explicit compiler directory, keeping containment independent.
    let tex_base = if tex {
        paths.normalize(if redirected {
            main.parent().unwrap_or(source_directory)
        } else {
            source_directory
        })
    } else {
        root.clone()
    };
    let mut tex_contexts = HashMap::from([(main.clone(), tex_base.clone())]);
    let mut tex_path_hints = tex_paths::IndexBuilder::default();
    let mut tex_limit_reached = false;
    let mut bibliography_paths = BTreeSet::new();
    let mut bibliography_limit_reached = false;
    let mut packages = BTreeSet::new();

    while visited.len() < MAX_PROJECT_FILES
        && let Some(path) = pending.pop()
    {
        if cancelled() {
            return None;
        }
        if !visited.insert(path.clone()) {
            continue;
        }
        let source = match if path == main {
            entry_source
                .take()
                .map_or_else(|| source_for(&path, &overrides), Ok)
        } else {
            source_for(&path, &overrides)
        } {
            Ok(source) => source,
            Err(error) => {
                index.completeness.unreadable_files.push(IndexReadFailure {
                    path,
                    kind: error.kind(),
                });
                continue;
            }
        };
        if path != main {
            index.subfiles.push(path.clone());
        }
        let complete = if tex {
            let context = tex_contexts
                .get(&path)
                .cloned()
                .unwrap_or_else(|| tex_base.clone());
            let mut file_hints = tex_paths::FileHints::default();
            let mut macro_inputs = Vec::new();
            let visit = tex::visit(
                &path,
                &root,
                &source,
                &mut index,
                &mut packages,
                |target, dependency, command| {
                    if matches!(dependency, tex::LocalDependency::Graphics) {
                        if let Some(resolved) =
                            tex::resolve_graphic(&root, &context, target, &mut paths)
                        {
                            file_hints.record(&root, &resolved, command, true);
                        }
                        // Graphics are hints only; the source project's index
                        // completeness still describes source and bibliography files.
                        return true;
                    }
                    if matches!(dependency, tex::LocalDependency::Bibliography) {
                        let Some(resolved) =
                            tex::resolve_bibliography(&root, &context, target, &mut paths)
                        else {
                            return false;
                        };
                        file_hints.record(&root, &resolved, command, false);
                        remember_bibliography(
                            &mut bibliography_paths,
                            &mut bibliography_limit_reached,
                            resolved,
                        );
                        return true;
                    }
                    let Some(resolved) = tex::resolve(&root, &context, target, &mut paths) else {
                        return false;
                    };
                    if overrides.contains_key(&resolved) || resolved.is_file() {
                        if macro_inputs.len() < MAX_PROJECT_FILES {
                            macro_inputs.push((command.clone(), resolved.clone()));
                        }
                        file_hints.record(&root, &resolved, command, false);
                    }
                    // subfiles uses subimport: nested inputs inherit the new
                    // directory until that subfile returns to its caller.
                    let next_context = if matches!(dependency, tex::LocalDependency::Subfile) {
                        resolved.parent().unwrap_or(&root).to_owned()
                    } else {
                        context.clone()
                    };
                    if let Some(previous) = tex_contexts.get(&resolved) {
                        file_hints.follow(&resolved);
                        // The same source executed under two import directories
                        // may resolve different inputs. Do not guess the second.
                        if *previous != next_context {
                            tex_path_hints.conflicting_context(resolved);
                            return false;
                        }
                        return true;
                    }
                    if tex_contexts.len() >= MAX_PROJECT_FILES {
                        tex_limit_reached = true;
                    } else {
                        file_hints.follow(&resolved);
                        tex_contexts.insert(resolved.clone(), next_context);
                        pending.push(resolved);
                    }
                    true
                },
                &mut cancelled,
            );
            Arc::make_mut(&mut index.tex_macro_files).record(&path, &source, macro_inputs);
            tex_path_hints.insert(path, &source, file_hints, visit.custom_graphics_search);
            visit.complete
        } else {
            visit_source_cancellable(
                &path,
                &source,
                &mut index,
                &mut packages,
                |target, dependency| {
                    let Some(resolved) =
                        resolve_local_project_path(&root, &path, target, dependency, &mut paths)
                    else {
                        return false;
                    };
                    if dependency == DependencyKind::Bibliography {
                        remember_bibliography(
                            &mut bibliography_paths,
                            &mut bibliography_limit_reached,
                            resolved,
                        );
                    } else if !visited.contains(&resolved) {
                        pending.push(resolved);
                    }
                    true
                },
                &mut cancelled,
            )
        };
        if !complete {
            return None;
        }
    }

    // Treat bibliographies as leaves. Load bounded TeX citation metadata
    // separately from source analysis.
    let mut citation_catalog = bibliography_summaries::Catalog::default();
    for path in bibliography_paths {
        if cancelled() {
            return None;
        }
        if visited.contains(&path) {
            continue;
        }
        if visited.len() >= MAX_PROJECT_FILES {
            bibliography_limit_reached = true;
            break;
        }
        visited.insert(path.clone());
        let readable = if overrides.contains_key(&path) {
            Ok(())
        } else {
            fs::metadata(&path).and_then(|metadata| {
                if metadata.is_file() {
                    Ok(())
                } else {
                    Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "bibliography path is not a file",
                    ))
                }
            })
        };
        match readable {
            Ok(()) => {
                if tex {
                    citation_catalog.record(&path, overrides.get(&path).copied());
                }
                index.subfiles.push(path);
            }
            Err(error) => index.completeness.unreadable_files.push(IndexReadFailure {
                path,
                kind: error.kind(),
            }),
        }
    }

    // Duplicate/cyclic pending entries do not mean that anything was omitted.
    index.completeness.file_limit_reached = tex_limit_reached
        || bibliography_limit_reached
        || pending.iter().any(|path| !visited.contains(path));
    index
        .completeness
        .unreadable_files
        .sort_by(|a, b| a.path.cmp(&b.path));
    index.update_warning();
    if tex && let Some(minimum) = index.outline.iter().map(|entry| entry.level).min() {
        for entry in &mut index.outline {
            entry.level = entry.level - minimum + 1;
        }
    }
    index.subfiles.sort();
    index.packages = packages.into_iter().collect();
    if tex {
        if cancelled() {
            return None;
        }
        index.rebuild_tex_label_definitions();
        index.tex_resolved_path_hints = Arc::new(tex_path_hints.finish());
        if !index.completeness.file_limit_reached && index.completeness.unreadable_files.is_empty()
        {
            index.tex_citations = Arc::new(citation_catalog.finish());
        }
    }
    index.rebuild_tag_references(tex);
    Some(index)
}

fn remember_bibliography(paths: &mut BTreeSet<PathBuf>, limited: &mut bool, path: PathBuf) {
    if paths.contains(&path) {
        return;
    }
    if paths.len() < MAX_PROJECT_FILES {
        paths.insert(path);
    } else {
        *limited = true;
    }
}

fn source_for<'a>(
    path: &Path,
    overrides: &'a HashMap<PathBuf, &'a str>,
) -> io::Result<Cow<'a, str>> {
    if let Some(source) = overrides.get(path) {
        Ok(Cow::Borrowed(*source))
    } else {
        fs::read_to_string(path).map(Cow::Owned)
    }
}

#[cfg(test)]
fn visit_source(
    path: &Path,
    source: &str,
    index: &mut ProjectIndex,
    packages: &mut BTreeSet<String>,
    local_file: impl FnMut(&str, DependencyKind) -> bool,
) {
    let _ = visit_source_cancellable(path, source, index, packages, local_file, &mut || false);
}

fn visit_source_cancellable(
    path: &Path,
    source: &str,
    index: &mut ProjectIndex,
    packages: &mut BTreeSet<String>,
    mut local_file: impl FnMut(&str, DependencyKind) -> bool,
    cancelled: &mut impl FnMut() -> bool,
) -> bool {
    let parsed = Source::detached(source);
    let lines = LineIndex::new(source);
    let mut visitor = ProjectVisitor {
        path,
        source,
        lines: &lines,
        index,
        packages,
        local_file: &mut local_file,
        cancelled,
        nodes_since_check: 0,
    };
    visitor.visit(LinkedNode::new(parsed.root()))
}

struct ProjectVisitor<'a, F, C> {
    path: &'a Path,
    source: &'a str,
    lines: &'a LineIndex,
    index: &'a mut ProjectIndex,
    packages: &'a mut BTreeSet<String>,
    local_file: &'a mut F,
    cancelled: &'a mut C,
    nodes_since_check: usize,
}

impl<F: FnMut(&str, DependencyKind) -> bool, C: FnMut() -> bool> ProjectVisitor<'_, F, C> {
    fn check_cancelled(&mut self) -> bool {
        self.nodes_since_check += 1;
        if self.nodes_since_check >= 256 {
            self.nodes_since_check = 0;
            if (self.cancelled)() {
                return false;
            }
        }
        true
    }

    fn visit(&mut self, node: LinkedNode<'_>) -> bool {
        if !self.check_cancelled() {
            return false;
        }
        match node.kind() {
            SyntaxKind::Heading => self.heading(&node),
            SyntaxKind::LetBinding => self.binding(&node),
            SyntaxKind::ModuleImport => self.dependency(&node, DependencyKind::Import),
            SyntaxKind::ModuleInclude => self.dependency(&node, DependencyKind::Include),
            SyntaxKind::FuncCall if !self.bibliography(&node) => return false,
            SyntaxKind::Label | SyntaxKind::RefMarker => self.reference(&node),
            _ => {}
        }
        for child in node.children() {
            if !self.visit(child) {
                return false;
            }
        }
        true
    }

    fn heading(&mut self, node: &LinkedNode<'_>) {
        let Some(heading) = node.get().cast::<ast::Heading>() else {
            return;
        };
        let body = node
            .children()
            .find(|child| child.kind() == SyntaxKind::Markup)
            .map(|child| self.source[child.range()].trim())
            .unwrap_or_default();
        if !body.is_empty() {
            self.index.outline.push(OutlineEntry {
                path: self.path.to_owned(),
                line: self.lines.line_at(node.offset()),
                level: heading.depth().get(),
                title: body.to_owned(),
            });
        }
    }

    fn binding(&mut self, node: &LinkedNode<'_>) {
        let Some(binding) = node.get().cast::<ast::LetBinding>() else {
            return;
        };
        let (bindings, kind) = match binding.kind() {
            ast::LetBindingKind::Closure(name) => (vec![name], SymbolKind::Function),
            ast::LetBindingKind::Normal(pattern) => (pattern.bindings(), SymbolKind::Definition),
        };
        for binding in bindings {
            self.index.symbols.push(SymbolEntry {
                path: self.path.to_owned(),
                line: self.lines.line_at(node.offset()),
                name: binding.as_str().to_owned(),
                kind,
            });
        }
    }

    fn dependency(&mut self, node: &LinkedNode<'_>, kind: DependencyKind) {
        let expression = match kind {
            DependencyKind::Import => node
                .get()
                .cast::<ast::ModuleImport>()
                .map(ast::ModuleImport::source),
            DependencyKind::Include => node
                .get()
                .cast::<ast::ModuleInclude>()
                .map(ast::ModuleInclude::source),
            DependencyKind::Bibliography => return,
        };
        let Some(expression) = expression else {
            return;
        };
        if let ast::Expr::Str(target) = expression {
            let target = target.get();
            if target.starts_with('@') {
                self.packages.insert(target.into());
            } else if target
                .rsplit_once('.')
                .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("typ"))
            {
                (self.local_file)(&target, kind);
            }
        } else {
            self.index
                .unresolved_dependencies
                .push(UnresolvedDependency {
                    path: self.path.to_owned(),
                    line: self.lines.line_at(node.offset()),
                    kind,
                    expression: self.source[node.range()].trim().to_owned(),
                });
        }
    }

    fn bibliography(&mut self, node: &LinkedNode<'_>) -> bool {
        let Some(call) = node.get().cast::<ast::FuncCall>() else {
            return true;
        };
        let is_bibliography = match call.callee() {
            ast::Expr::Ident(name) => name.as_str() == "bibliography",
            ast::Expr::FieldAccess(field) => {
                field.field().as_str() == "bibliography"
                    && matches!(field.target(), ast::Expr::Ident(name) if name.as_str() == "std")
            }
            _ => false,
        };
        if !is_bibliography {
            return true;
        }
        let Some(argument) = call
            .args()
            .items()
            .find(|argument| !matches!(argument, ast::Arg::Named(_)))
        else {
            return true;
        };
        let mut complete = true;
        match argument {
            ast::Arg::Pos(ast::Expr::Array(array)) => {
                for item in array.items() {
                    if !self.check_cancelled() {
                        return false;
                    }
                    match item {
                        ast::ArrayItem::Pos(value) => complete &= self.bibliography_target(value),
                        ast::ArrayItem::Spread(_) => complete = false,
                    }
                }
            }
            ast::Arg::Pos(value) => complete = self.bibliography_target(value),
            _ => complete = false,
        }
        if !complete {
            self.index
                .unresolved_dependencies
                .push(UnresolvedDependency {
                    path: self.path.to_owned(),
                    line: self.lines.line_at(node.offset()),
                    kind: DependencyKind::Bibliography,
                    expression: self.source[node.range()].trim().to_owned(),
                });
        }
        true
    }

    fn bibliography_target(&mut self, target: ast::Expr<'_>) -> bool {
        if let ast::Expr::Str(target) = target {
            (self.local_file)(&target.get(), DependencyKind::Bibliography)
        } else {
            false
        }
    }

    fn reference(&mut self, node: &LinkedNode<'_>) {
        let entries = if node.kind() == SyntaxKind::Label {
            &mut self.index.tags
        } else {
            &mut self.index.references
        };
        entries.push(ReferenceEntry {
            path: self.path.to_owned(),
            line: self.lines.line_at(node.offset()),
            label: self.source[node.range()].to_owned(),
            tex_kind: None,
        });
    }
}

fn tag_key(label: &str) -> &str {
    label
        .strip_prefix('<')
        .and_then(|label| label.strip_suffix('>'))
        .unwrap_or(label)
}

struct LineIndex {
    starts: Vec<usize>,
}

impl LineIndex {
    fn new(source: &str) -> Self {
        let mut starts = vec![0];
        starts.extend(
            source
                .match_indices('\n')
                .map(|(byte, newline)| byte + newline.len()),
        );
        Self { starts }
    }

    fn line_at(&self, byte: usize) -> usize {
        self.starts.partition_point(|start| *start <= byte)
    }
}

fn resolve_local_project_path(
    root: &Path,
    source: &Path,
    target: &str,
    dependency: DependencyKind,
    paths: &mut PathNormalizer,
) -> Option<PathBuf> {
    let target = Path::new(target);
    let (base, target) = if target.is_absolute() {
        (
            root,
            target.strip_prefix(Component::RootDir.as_os_str()).ok()?,
        )
    } else {
        (source.parent()?, target)
    };
    // Unsaved sources may have parents that do not exist yet. Normalize their
    // literal `..` components before filesystem canonicalization, preserving
    // override identity and rejecting lexical workspace escapes.
    let mut relative = base.strip_prefix(root).ok()?.to_owned();
    for component in target.components() {
        match component {
            Component::Normal(name) => relative.push(name),
            Component::CurDir => {}
            Component::ParentDir if relative.pop() => {}
            _ => return None,
        }
    }
    let candidate = paths.normalize(&root.join(relative));
    (candidate.starts_with(root)
        && candidate.extension().is_some_and(|extension| {
            if dependency == DependencyKind::Bibliography {
                ["bib", "yml", "yaml"]
                    .iter()
                    .any(|allowed| extension.eq_ignore_ascii_case(allowed))
            } else {
                extension.eq_ignore_ascii_case("typ")
            }
        }))
    .then_some(candidate)
}

#[derive(Default)]
struct PathNormalizer {
    // Per traversal, bounded independently of the number of missing imports.
    parents: HashMap<PathBuf, PathBuf>,
    resolved: HashMap<PathBuf, PathBuf>,
    #[cfg(test)]
    attempts: usize,
}

impl PathNormalizer {
    fn normalize(&mut self, path: &Path) -> PathBuf {
        if let Some(resolved) = self.resolved.get(path) {
            return resolved.clone();
        }
        #[cfg(test)]
        {
            self.attempts += 1;
        }
        let resolved = path.canonicalize().unwrap_or_else(|_| {
            // Missing/unsaved files must use the same workspace identity as existing
            // files, including aliases such as /var -> /private/var on macOS.
            match (path.parent(), path.file_name()) {
                (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => {
                    if let Some(canonical) = self.parents.get(parent) {
                        return canonical.join(name);
                    }
                    let canonical = self.normalize(parent);
                    if self.parents.len() < MAX_PROJECT_FILES {
                        self.parents.insert(parent.to_owned(), canonical.clone());
                    }
                    canonical.join(name)
                }
                _ => path.to_owned(),
            }
        });
        if self.resolved.len() < MAX_PROJECT_FILES {
            self.resolved.insert(path.to_owned(), resolved.clone());
        }
        resolved
    }
}

#[cfg(test)]
mod bibliography_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_siblings_reuse_one_parent_lookup_and_cache_is_bounded() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let mut paths = PathNormalizer::default();
        for index in 0..64 {
            let missing = root.join(format!("missing-{index}.typ"));
            assert_eq!(paths.normalize(&missing), missing);
        }
        assert_eq!(
            paths.attempts, 65,
            "one attempt per file plus one shared parent"
        );
        assert_eq!(paths.parents.len(), 1);
        for index in 0..MAX_PROJECT_FILES + 10 {
            paths.normalize(&root.join(format!("missing-dir-{index}/file.typ")));
        }
        assert_eq!(paths.parents.len(), MAX_PROJECT_FILES);
        assert_eq!(paths.resolved.len(), MAX_PROJECT_FILES);
        assert!(
            PathNormalizer::default().parents.is_empty(),
            "no cache survives an indexing pass"
        );
    }

    #[test]
    fn repeated_dependencies_reuse_resolution_without_filesystem_work() {
        let directory = tempfile::tempdir().unwrap();
        let bibliography = directory.path().join("references.bib");
        fs::write(&bibliography, "@article{reference}").unwrap();
        let mut paths = PathNormalizer::default();
        let expected = paths.normalize(&bibliography);
        assert_eq!(paths.attempts, 1);
        for _ in 0..10000 {
            assert_eq!(paths.normalize(&bibliography), expected);
        }
        assert_eq!(
            paths.attempts, 1,
            "duplicate declarations must not re-canonicalize paths"
        );
        assert_eq!(paths.resolved.len(), 1);
        assert!(
            PathNormalizer::default().resolved.is_empty(),
            "resolution caches never survive an indexing pass"
        );
    }

    fn virtual_project(children: usize) -> ProjectIndex {
        let project = tempfile::tempdir().unwrap();
        let main = project.path().join("main.typ");
        let mut source = "= Main\n#include \"main.typ\"\n".to_owned();
        let mut overrides = BTreeMap::new();
        for child in 0..children {
            source.push_str(&format!("#include \"child-{child}.typ\"\n"));
            overrides.insert(
                project.path().join(format!("child-{child}.typ")),
                format!("= Child {child}\n"),
            );
        }
        // Keep a duplicate pending at the exact traversal boundary.
        if children > 0 {
            source.push_str("#include \"child-0.typ\"\n");
        }
        overrides.insert(main.clone(), source);
        analyze_project(project.path(), &main, &overrides)
    }

    #[test]
    fn traversal_cutoff_reports_only_unvisited_files_and_bounds_work() {
        let complete = virtual_project(MAX_PROJECT_FILES - 1);
        assert_eq!(complete.outline.len(), MAX_PROJECT_FILES);
        assert!(!complete.completeness.file_limit_reached);
        assert!(
            complete.warning().is_none(),
            "duplicates and cycles are not omissions"
        );
        let partial = virtual_project(MAX_PROJECT_FILES);
        assert_eq!(partial.outline.len(), MAX_PROJECT_FILES);
        assert_eq!(partial.subfiles.len(), MAX_PROJECT_FILES - 1);
        assert!(partial.completeness.file_limit_reached);
        assert!(partial.completeness.unreadable_files.is_empty());
        assert_eq!(
            partial.warning(),
            Some("Partial project index · 256-file limit reached")
        );
        assert!(std::ptr::eq(
            partial.warning().unwrap(),
            partial.warning().unwrap()
        ));
    }

    #[test]
    fn read_failures_are_deduplicated_and_overrides_recover_without_disk_reads() {
        let project = tempfile::tempdir().unwrap();
        let main = project.path().join("main.typ");
        let missing = project.path().join("missing.typ");
        let invalid = project.path().join("invalid.typ");
        fs::write(&main, "= Available\n#include \"missing.typ\"\n#include \"missing.typ\"\n#include \"invalid.typ\"\n#include target\n").unwrap();
        fs::write(&invalid, [0xff, 0xfe]).unwrap();
        let index = analyze_project(project.path(), &main, &BTreeMap::new());
        assert_eq!(index.outline.len(), 1);
        assert_eq!(index.unresolved_dependencies.len(), 1);
        assert_eq!(
            index.completeness.unreadable_files,
            vec![
                IndexReadFailure {
                    path: invalid.canonicalize().unwrap(),
                    kind: io::ErrorKind::InvalidData
                },
                IndexReadFailure {
                    path: project.path().canonicalize().unwrap().join("missing.typ"),
                    kind: io::ErrorKind::NotFound
                },
            ]
        );
        let warning = index.warning().unwrap();
        assert!(
            warning.starts_with(
                "Partial project index · unreadable files: 2 · dynamic dependencies: 1"
            )
        );
        assert!(warning.contains("main.typ:5:"));
        assert!(warning.contains("include target"));
        assert!(warning.contains("Keep computed paths if intentional"));
        assert!(warning.contains("missing.typ"));
        let overrides = BTreeMap::from([
            (missing, "= Unsaved\n".to_owned()),
            (invalid, "= Recovered\n".to_owned()),
            (
                main.clone(),
                "#include \"missing.typ\"\n#include \"invalid.typ\"\n".to_owned(),
            ),
        ]);
        let recovered = analyze_project(project.path(), &main, &overrides);
        assert_eq!(recovered.outline.len(), 2);
        assert!(recovered.completeness.unreadable_files.is_empty());
        assert!(recovered.warning().is_none());
    }

    #[test]
    fn missing_entry_is_partial_but_package_policy_is_not_a_read_failure() {
        let project = tempfile::tempdir().unwrap();
        let main = project.path().join("main.typ");
        let missing = analyze_project(project.path(), &main, &BTreeMap::new());
        assert_eq!(missing.completeness.unreadable_files.len(), 1);
        assert!(missing.warning().is_some());
        fs::write(&main, "#import \"@preview/nonexistent-package:0.0.0\": *\n").unwrap();
        let package = analyze_project(project.path(), &main, &BTreeMap::new());
        assert_eq!(package.packages, ["@preview/nonexistent-package:0.0.0"]);
        assert!(package.warning().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn missing_files_and_unsaved_overrides_share_symlinked_workspace_identity() {
        let project = tempfile::tempdir().unwrap();
        let root = project.path().join("workspace");
        fs::create_dir(&root).unwrap();
        let alias = project.path().join("alias");
        std::os::unix::fs::symlink(&root, &alias).unwrap();
        let main = alias.join("not-created-yet/main.typ");
        let missing = analyze_project(&alias, &main, &BTreeMap::new());
        assert_eq!(
            missing.completeness.unreadable_files[0].path,
            root.canonicalize()
                .unwrap()
                .join("not-created-yet/main.typ")
        );
        let overrides = BTreeMap::from([(main.clone(), "= Unsaved\n".to_owned())]);
        let unsaved = analyze_project(&root, &main, &overrides);
        assert_eq!(unsaved.outline[0].title, "Unsaved");
        assert!(unsaved.warning().is_none());
    }

    #[test]
    fn indexes_recursive_project_structure_and_unsaved_overrides() {
        let project = tempfile::tempdir().unwrap();
        let main = project.path().join("main.typ");
        let chapter = project.path().join("chapters/one.typ");
        fs::create_dir_all(chapter.parent().unwrap()).unwrap();
        fs::write(
            &main,
            "= Book\n#import \"chapters/one.typ\"\n#import \"@preview/cetz:0.3.2\"\n#let accent = blue\n",
        )
        .unwrap();
        fs::write(&chapter, "== Old title\n#let old(x) = x\n").unwrap();

        let overrides = BTreeMap::from([(
            chapter.clone(),
            "== New title\n#let render(body) = body\n".to_owned(),
        )]);
        let index = analyze_project(project.path(), &main, &overrides);

        assert_eq!(index.subfiles, vec![chapter.canonicalize().unwrap()]);
        assert_eq!(
            index
                .outline
                .iter()
                .map(|entry| entry.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Book", "New title"]
        );
        assert_eq!(index.packages, vec!["@preview/cetz:0.3.2"]);
        assert!(
            index
                .symbols
                .iter()
                .any(|symbol| { symbol.name == "render" && symbol.kind == SymbolKind::Function })
        );
        assert!(!index.symbols.iter().any(|symbol| symbol.name == "old"));
    }

    #[test]
    fn ignores_comments_cycles_and_paths_outside_the_project() {
        let project = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let main = project.path().join("main.typ");
        let child = project.path().join("child.typ");
        fs::write(
            &main,
            format!(
                "#include \"child.typ\"\n// #include \"missing.typ\"\n#include \"{}\"\n",
                outside.path().join("outside.typ").display()
            ),
        )
        .unwrap();
        fs::write(&child, "#include \"main.typ\"\n").unwrap();
        fs::write(outside.path().join("outside.typ"), "= Secret\n").unwrap();

        let index = analyze_project(project.path(), &main, &BTreeMap::new());
        assert_eq!(index.subfiles, vec![child.canonicalize().unwrap()]);
        assert!(index.outline.is_empty());
    }

    #[test]
    fn indexes_document_tags_and_references_but_not_package_names() {
        let project = tempfile::tempdir().unwrap();
        let main = project.path().join("main.typ");
        fs::write(
            &main,
            "= Main <chapter>
See @chapter and @figure. #link(<appendix>)[Appendix]
#import \"@preview/cetz:0.3.2\"
",
        )
        .unwrap();

        let index = analyze_project(project.path(), &main, &BTreeMap::new());

        assert_eq!(
            index
                .references
                .iter()
                .map(|reference| reference.label.as_str())
                .collect::<Vec<_>>(),
            ["@chapter", "@figure"]
        );
        assert_eq!(
            index
                .tags
                .iter()
                .map(|entry| (entry.label.as_str(), entry.line))
                .collect::<Vec<_>>(),
            [("<chapter>", 1), ("<appendix>", 2)]
        );
        assert!(index.references.iter().all(|reference| reference.line == 2));
        assert_eq!(index.reference_indexes_for_tag("chapter"), &[0]);
        assert!(index.reference_indexes_for_tag("appendix").is_empty());
    }

    #[test]
    fn project_index_accepts_case_insensitive_typst_extensions() {
        let project = tempfile::tempdir().unwrap();
        let main = project.path().join("main.TYP");
        fs::write(&main, "#include \"chapter.TyP\"").unwrap();
        fs::write(project.path().join("chapter.TyP"), "= Chapter").unwrap();

        let index = analyze_project(project.path(), &main, &BTreeMap::new());

        assert_eq!(
            index.subfiles,
            vec![project.path().join("chapter.TyP").canonicalize().unwrap()]
        );
    }

    #[test]
    fn reference_index_ignores_strings_comments_and_raw_blocks() {
        let mut index = ProjectIndex::default();
        let mut packages = BTreeSet::new();
        visit_source(
            Path::new("main.typ"),
            "// @comment <comment>\n/* @block <block> */\n#let s = \"@string <string>\"\n`@raw <raw>`\n= Chapter <real>\nSee @real.",
            &mut index,
            &mut packages,
            |_, _| true,
        );
        assert_eq!(
            index
                .references
                .iter()
                .map(|r| (r.label.as_str(), r.line))
                .collect::<Vec<_>>(),
            vec![("@real", 6)]
        );
    }

    #[test]
    fn tag_index_ignores_strings_comments_and_raw_blocks() {
        let mut index = ProjectIndex::default();
        visit_source(
            Path::new("main.typ"),
            "// <comment>\n`<raw>`\n#let s = \"<string>\"\n= Chapter <real>\nSee @real.",
            &mut index,
            &mut BTreeSet::new(),
            |_, _| true,
        );
        assert_eq!(
            index
                .tags
                .iter()
                .map(|entry| (entry.label.as_str(), entry.line))
                .collect::<Vec<_>>(),
            [("<real>", 4)]
        );
    }

    #[test]
    fn comments_and_raw_examples_contribute_no_live_index_entries() {
        let project = tempfile::tempdir().unwrap();
        let main = project.path().join("main.typ");
        let child = project.path().join("child.typ");
        fs::write(&child, "= Child\n").unwrap();
        fs::write(
            &main,
            r###"/*
= Comment heading
#let comment_definition = 1
#include "child.typ"
*/
```typ
= Sample heading
#let sample_definition = 1
#include "child.typ"
```
= Real heading
#let real = 2
"###,
        )
        .unwrap();

        let index = analyze_project(project.path(), &main, &BTreeMap::new());
        assert_eq!(
            index
                .outline
                .iter()
                .map(|entry| entry.title.as_str())
                .collect::<Vec<_>>(),
            ["Real heading"]
        );
        assert_eq!(
            index
                .symbols
                .iter()
                .map(|symbol| symbol.name.as_str())
                .collect::<Vec<_>>(),
            ["real"]
        );
        assert!(index.subfiles.is_empty());
    }

    #[test]
    fn multiline_syntax_and_code_block_bindings_are_visited() {
        let project = tempfile::tempdir().unwrap();
        let main = project.path().join("main.typ");
        let child = project.path().join("child.typ");
        fs::write(
            &main,
            "#import \"child.typ\": (\n  chapter,\n)\n#let render(\n  body,\n) = body\n#let values = {\n  let nested = 1\n  nested\n}\n",
        )
        .unwrap();
        fs::write(&child, "= Child\n").unwrap();

        let index = analyze_project(project.path(), &main, &BTreeMap::new());
        assert_eq!(index.subfiles, vec![child.canonicalize().unwrap()]);
        assert!(index.symbols.iter().any(|symbol| {
            symbol.name == "render" && symbol.kind == SymbolKind::Function && symbol.line == 4
        }));
        assert!(index.symbols.iter().any(|symbol| {
            symbol.name == "nested" && symbol.kind == SymbolKind::Definition && symbol.line == 8
        }));
    }

    #[test]
    fn dynamic_dependencies_are_reported_but_not_followed() {
        let project = tempfile::tempdir().unwrap();
        let main = project.path().join("main.typ");
        let child = project.path().join("child.typ");
        fs::write(
            &main,
            "#let target = \"child.typ\"\n#include target\n#import target\n",
        )
        .unwrap();
        fs::write(&child, "= Child\n").unwrap();

        let index = analyze_project(project.path(), &main, &BTreeMap::new());
        assert!(index.subfiles.is_empty());
        assert_eq!(
            index
                .unresolved_dependencies
                .iter()
                .map(|dependency| (dependency.kind, dependency.line))
                .collect::<Vec<_>>(),
            [(DependencyKind::Include, 2), (DependencyKind::Import, 3)]
        );
    }

    #[test]
    fn line_index_maps_many_offsets_without_rescanning_prefixes() {
        let source = (1..=10_000)
            .map(|line| format!("line {line}\n"))
            .collect::<String>();
        let lines = LineIndex::new(&source);
        let offsets = source.match_indices("line ").map(|(byte, _)| byte);
        assert_eq!(
            offsets
                .enumerate()
                .map(|(index, byte)| lines.line_at(byte) == index + 1)
                .filter(|correct| *correct)
                .count(),
            10_000
        );
    }

    #[test]
    fn repeated_aliases_and_cycles_index_each_file_once() {
        let project = tempfile::tempdir().unwrap();
        let main = project.path().join("main.typ");
        let child = project.path().join("child.typ");
        fs::create_dir(project.path().join("nested")).unwrap();
        fs::write(
            &main,
            "= Root\n#include \"./child.typ\"\n#include \"nested/../child.typ\"\n",
        )
        .unwrap();
        fs::write(&child, "== On disk\n#include \"main.typ\"\n").unwrap();

        let aliased_child = project.path().join("nested/../child.typ");
        let overrides = BTreeMap::from([(
            aliased_child,
            "== Unsaved\n#let render(body) = body\n#include \"main.typ\"\n".to_owned(),
        )]);
        let index = analyze_project(project.path(), &main, &overrides);

        assert_eq!(index.subfiles, vec![child.canonicalize().unwrap()]);
        assert_eq!(
            index
                .outline
                .iter()
                .map(|entry| entry.title.as_str())
                .collect::<Vec<_>>(),
            ["Root", "Unsaved"]
        );
        assert_eq!(
            index
                .symbols
                .iter()
                .filter(|symbol| symbol.name == "render")
                .count(),
            1
        );
    }

    #[test]
    fn duplicate_references_keep_stack_order_while_public_lists_stay_sorted() {
        let project = tempfile::tempdir().unwrap();
        let main = project.path().join("main.typ");
        let first = project.path().join("a.typ");
        let second = project.path().join("b.typ");
        fs::write(
            &main,
            "= Main\n#include \"a.typ\"\n#include \"b.typ\"\n#include \"a.typ\"\n#import \"@preview/zeta:1.0\"\n",
        )
        .unwrap();
        fs::write(&first, "== A\n#import \"@preview/alpha:1.0\"\n").unwrap();
        fs::write(&second, "== B\n#import \"@preview/zeta:1.0\"\n").unwrap();

        let index = analyze_project(project.path(), &main, &BTreeMap::new());

        assert_eq!(
            index
                .outline
                .iter()
                .map(|entry| entry.title.as_str())
                .collect::<Vec<_>>(),
            ["Main", "A", "B"]
        );
        assert_eq!(
            index.subfiles,
            [first, second]
                .map(|path| path.canonicalize().unwrap())
                .to_vec()
        );
        assert_eq!(index.packages, ["@preview/alpha:1.0", "@preview/zeta:1.0"]);
    }

    #[test]
    fn first_btree_override_wins_when_paths_alias_the_same_file() {
        let project = tempfile::tempdir().unwrap();
        let main = project.path().join("main.typ");
        let child = project.path().join("child.typ");
        fs::create_dir(project.path().join("a")).unwrap();
        fs::write(&main, "#include \"child.typ\"\n").unwrap();
        fs::write(&child, "= Disk\n").unwrap();

        let overrides = BTreeMap::from([
            (
                project.path().join("a/../child.typ"),
                "= First\n".to_owned(),
            ),
            (child, "= Second\n".to_owned()),
        ]);
        let index = analyze_project(project.path(), &main, &overrides);

        assert_eq!(index.outline[0].title, "First");
    }
}
