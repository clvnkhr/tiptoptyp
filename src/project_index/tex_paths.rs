//! Source-aligned path hints from the same traversal as the TeX project index.
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TexPathHint {
    pub(crate) bytes: Range<usize>,
    pub(crate) text: Arc<str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TexPathHints {
    source_digest: [u8; 32],
    hints: Vec<TexPathHint>,
}

impl TexPathHints {
    // Called only when rebuilding the editor's layout cache. A fresh result
    // for the same path can still have different source offsets.
    pub(crate) fn for_source(&self, source: &str) -> &[TexPathHint] {
        if self.source_digest == source_digest(source) {
            &self.hints
        } else {
            &[]
        }
    }
}

fn source_digest(source: &str) -> [u8; 32] {
    Sha256::digest(source.as_bytes()).into()
}

struct PathGroup {
    bytes: Range<usize>,
    paths: Vec<String>,
    graphic: bool,
}

#[derive(Default)]
pub(super) struct FileHints {
    hints: Vec<PathGroup>,
    children: HashSet<PathBuf>,
}

impl FileHints {
    pub(super) fn follow(&mut self, child: &Path) {
        self.children.insert(child.to_owned());
    }

    pub(super) fn record(
        &mut self,
        root: &Path,
        resolved: &Path,
        bytes: Range<usize>,
        graphic: bool,
    ) {
        let Some(relative) = resolved
            .strip_prefix(root)
            .ok()
            .and_then(Path::to_str)
            .filter(|text| !text.chars().any(char::is_control))
        else {
            return;
        };
        let text = relative.replace(std::path::MAIN_SEPARATOR, "/");
        if let Some(group) = self.hints.last_mut().filter(|group| group.bytes == bytes) {
            group.paths.push(text);
        } else {
            self.hints.push(PathGroup {
                bytes,
                paths: vec![text],
                graphic,
            });
        }
    }
}

#[derive(Default)]
pub(super) struct IndexBuilder {
    files: HashMap<PathBuf, (FileHints, [u8; 32])>,
    conflicts: HashSet<PathBuf>,
    custom_graphics_search: bool,
}

impl IndexBuilder {
    pub(super) fn conflicting_context(&mut self, path: PathBuf) {
        self.conflicts.insert(path);
    }

    pub(super) fn insert(
        &mut self,
        path: PathBuf,
        source: &str,
        file: FileHints,
        custom_graphics_search: bool,
    ) {
        self.custom_graphics_search |= custom_graphics_search;
        if !file.hints.is_empty() || !file.children.is_empty() {
            let digest = if file.hints.is_empty() {
                [0; 32]
            } else {
                source_digest(source)
            };
            self.files.insert(path, (file, digest));
        }
    }

    pub(super) fn finish(mut self) -> HashMap<PathBuf, TexPathHints> {
        // A file reached through conflicting subimport contexts can change
        // the resolution of its descendants as well as its own commands.
        // Removal is also the visited check for cyclic input graphs.
        let mut conflicts: Vec<_> = self.conflicts.into_iter().collect();
        while let Some(path) = conflicts.pop() {
            if let Some((file, _)) = self.files.remove(&path) {
                conflicts.extend(file.children);
            }
        }
        self.files
            .into_iter()
            .filter_map(|(path, (file, source_digest))| {
                let mut hints: Vec<_> = file
                    .hints
                    .into_iter()
                    .filter(|group| !group.graphic || !self.custom_graphics_search)
                    .map(|group| TexPathHint {
                        bytes: group.bytes,
                        text: group.paths.join(", ").into(),
                    })
                    .collect();
                hints.sort_unstable_by_key(|hint| hint.bytes.end);
                (!hints.is_empty()).then_some((
                    path,
                    TexPathHints {
                        source_digest,
                        hints,
                    },
                ))
            })
            .collect()
    }
}
