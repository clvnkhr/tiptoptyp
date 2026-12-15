//! A read-only prefix for macro refactoring. Reuse the workspace index's
//! resolved paths, including unsaved buffers. Never edit an included file.
use super::{Analysis, Kind, Plan};
use std::{
    borrow::Cow,
    collections::BTreeMap,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

const MAX_BYTES: usize = 1024 * 1024;
const MAX_FILES: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
struct File {
    text: Arc<str>,
    inputs: Vec<(Range<usize>, PathBuf)>,
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub(crate) struct Files {
    bytes: usize,
    files: BTreeMap<PathBuf, File>,
}

impl Files {
    pub(crate) fn record(
        &mut self,
        path: &Path,
        source: &str,
        inputs: Vec<(Range<usize>, PathBuf)>,
    ) {
        if self.bytes + source.len() > MAX_BYTES
            || (inputs.is_empty()
                && ![
                    r"\newcommand",
                    r"\newtheorem",
                    r"\def",
                    r"\renewcommand",
                    r"\usepackage",
                    r"\RequirePackage",
                ]
                .iter()
                .any(|word| source.contains(word)))
        {
            return;
        }
        self.bytes += source.len();
        self.files.insert(
            path.into(),
            File {
                text: source.into(),
                inputs,
            },
        );
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub(crate) struct Dependencies(BTreeMap<PathBuf, Arc<str>>);

impl Dependencies {
    pub(crate) fn current(&self, mut matches: impl FnMut(&Path, &str) -> bool) -> bool {
        self.0.iter().all(|(path, text)| matches(path, text))
    }

    fn read<'a>(&mut self, files: &'a Files, path: &Path) -> Option<&'a File> {
        let file = files.files.get(path)?;
        if self.0.len() >= MAX_FILES || self.0.insert(path.into(), file.text.clone()).is_some() {
            return None;
        }
        Some(file)
    }

    /// Expand only top-level literal inputs in the preamble. An unknown
    /// import stays in the analysis as a possible redefinition barrier.
    fn expand(&mut self, files: &Files, file: &File, until: usize) -> Option<(String, usize)> {
        let mut prefix = String::new();
        let mut copied = 0;
        if file.inputs.is_empty() {
            return Some((prefix, copied));
        }
        let analysis = Analysis::lexical(&file.text).ok()?;
        let mut depth = 0usize;
        let mut at = 0;
        for (range, path) in &file.inputs {
            if range.end > until {
                break;
            }
            while let Some(t) = analysis
                .tokens
                .get(at)
                .filter(|t| t.bytes.start < range.start)
            {
                match t.kind {
                    Kind::Open => depth += 1,
                    Kind::Close => depth -= 1,
                    Kind::Word(ref word) if word == "begin" => return Some((prefix, copied)),
                    _ => {}
                }
                at += 1;
            }
            let token = analysis.tokens.get(at)?;
            if depth != 0
                || token.bytes.start != range.start
                || !matches!(token.kind.word(), Some("input" | "include"))
                || !files.files.contains_key(path)
            {
                continue;
            }
            let child = self.read(files, path)?;
            let (mut body, end) = self.expand(files, child, child.text.len())?;
            body.push_str(&child.text[end..]);
            // Only declaration-only files can be spliced into the editable
            // document's analysis. No hidden body uses enter Inline All.
            let declarations = Analysis::new(&body).ok()?;
            let mut fields = declarations
                .definitions
                .iter()
                .map(|d| d.tokens.clone())
                .chain(declarations.preamble_metadata.iter().cloned())
                .collect::<Vec<_>>();
            // Literal package declarations may precede definitions in a
            // shared header. Preserve them as redefinition barriers.
            for &at in &declarations.imports {
                if !matches!(
                    declarations.tokens[at].kind.word(),
                    Some("usepackage" | "RequirePackage")
                ) {
                    return None;
                }
                let options = declarations.optional(at + 1).ok()?;
                let packages = declarations
                    .argument(options.map_or(at + 1, |arg| arg.end))
                    .ok()?;
                if !packages.braced
                    || declarations.tokens[at + 1..packages.end]
                        .iter()
                        .any(|token| {
                            !matches!(
                                token.kind,
                                Kind::Character(_) | Kind::Open | Kind::Close | Kind::Space
                            )
                        })
                {
                    return None;
                }
                fields.push(at..packages.end);
            }
            fields.sort_unstable_by_key(|r| r.start);
            let mut fields = fields.into_iter().peekable();
            for (i, t) in declarations.tokens.iter().enumerate() {
                while fields.peek().is_some_and(|r| r.end <= i) {
                    fields.next();
                }
                if !matches!(t.kind, Kind::Space | Kind::Paragraph)
                    && !fields.peek().is_some_and(|r| r.contains(&i))
                {
                    return None;
                }
            }
            prefix.push_str(&file.text[copied..range.start]);
            prefix.push_str(&body);
            prefix.push_str("%\n");
            copied = range.end;
        }
        Some((prefix, copied))
    }
}

pub(crate) struct Source<'a> {
    pub(crate) text: Cow<'a, str>,
    pub(crate) dependencies: Dependencies,
    original: &'a str,
    replaced: usize,
    inserted: usize,
}

impl<'a> Source<'a> {
    pub(crate) fn new(
        source: &'a str,
        path: Option<&Path>,
        index: &crate::project_index::ProjectIndex,
    ) -> Self {
        let mut result = Self {
            text: Cow::Borrowed(source),
            dependencies: Dependencies::default(),
            original: source,
            replaced: 0,
            inserted: 0,
        };
        if let Some(path) = path
            && let Some(entry) = index.tex_entry.as_deref()
            && let Some((mut prefix, replaced, dependencies)) =
                Self::prefix(source, path, entry, &index.tex_macro_files)
        {
            result.inserted = prefix.len();
            result.replaced = replaced;
            result.dependencies = dependencies;
            prefix.push_str(&source[replaced..]);
            result.text = Cow::Owned(prefix);
        }
        result
    }

    fn prefix(
        source: &str,
        path: &Path,
        entry: &Path,
        files: &Files,
    ) -> Option<(String, usize, Dependencies)> {
        let mut dependencies = Dependencies::default();
        let main = files.files.get(entry)?;
        if path == entry {
            if main.inputs.is_empty() || main.text.as_ref() != source {
                return None;
            }
            let (prefix, end) = dependencies.expand(files, main, source.len())?;
            return (end != 0).then_some((prefix, end, dependencies));
        }
        // A body fragment inherits its parent's preamble only for a unique,
        // direct inclusion. Check intervening imports and definitions too.
        let mut calls = main.inputs.iter().filter(|(_, target)| target == path);
        let (call, _) = calls.next()?;
        if calls.next().is_some() {
            return None;
        }
        dependencies.read(files, entry)?;
        let (mut prefix, end) = dependencies.expand(files, main, call.start)?;
        prefix.push_str(&main.text[end..call.start]);
        let begin = prefix.find(r"\begin{document}")?;
        let body = &prefix[begin + r"\begin{document}".len()..];
        if !body.trim().is_empty() {
            return None;
        }
        prefix.truncate(begin);
        prefix.push_str("%\n");
        Some((prefix, 0, dependencies))
    }

    pub(crate) fn offset(&self, byte: usize) -> Option<usize> {
        Some(byte.checked_sub(self.replaced)? + self.inserted)
    }

    pub(crate) fn selection(&self, bytes: Range<usize>) -> Result<Range<usize>, String> {
        self.offset(bytes.start)
            .zip(self.offset(bytes.end))
            .map(|(start, end)| start..end)
            .ok_or_else(|| "Select an expression after the imported definitions.".into())
    }

    pub(crate) fn local(&self, mut plan: Plan) -> Result<Plan, String> {
        if self.inserted == 0 {
            return Ok(plan);
        }
        if !plan.replacement.starts_with(&self.text[..self.inserted])
            || plan.selection.start < self.inserted
        {
            return Err("The refactoring would change the imported preamble.".into());
        }
        plan.replacement
            .replace_range(..self.inserted, &self.original[..self.replaced]);
        plan.selection = plan.selection.start - self.inserted + self.replaced
            ..plan.selection.end - self.inserted + self.replaced;
        plan.original = self.original.into();
        Ok(plan)
    }
}
