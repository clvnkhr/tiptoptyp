//! Bounded, compiler-owned input for the next Tectonic build of an open tab.
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 2 * 1024 * 1024;
const MAX_OUTPUTS: usize = 64;

#[derive(PartialEq, Eq)]
pub(super) struct Files(BTreeMap<OsString, Vec<u8>>);

impl Files {
    pub(super) fn read(pdf: &Path, source_dir: &Path) -> Option<Self> {
        let names = |extensions: &[&str]| {
            extensions
                .iter()
                .map(|ext| pdf.with_extension(ext).file_name().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        let states = names(&[
            "aux", "toc", "out", "lof", "lot", "nav", "snm", "bbl", "bcf", "run.xml",
        ]);
        let artifacts = names(&["pdf", "log", "blg", "synctex", "synctex.gz"]);
        let mut retained = BTreeMap::new();
        let mut remaining = MAX_BYTES;
        for (index, entry) in fs::read_dir(pdf.parent()?).ok()?.enumerate() {
            let entry = entry.ok()?;
            let filename = entry.file_name();
            if index >= MAX_OUTPUTS {
                return None;
            }
            if filename == "biber-bin" && entry.file_type().ok()?.is_dir() {
                continue;
            }
            if !entry.file_type().ok()?.is_file() {
                return None;
            }
            if artifacts.contains(&filename) {
                continue;
            }
            let data = read_bounded(&entry.path(), &mut remaining)?;
            if states.contains(&filename) {
                retained.insert(filename, data);
            } else if Path::new(&filename)
                .extension()
                .is_some_and(|ext| ext == "bib")
            {
                // Tectonic copies Biber's local inputs back to its output
                // directory. These are never staged into the next mirror.
                if read_bounded(&source_dir.join(filename), &mut remaining)? != data {
                    return None;
                }
            } else {
                return None;
            }
        }
        (!retained.is_empty()).then_some(Self(retained))
    }

    pub(super) fn stage(&self, source_dir: &Path) -> io::Result<Staged> {
        let mut staged = Staged(Vec::with_capacity(self.0.len()));
        for (name, contents) in &self.0 {
            let path = source_dir.join(name);
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)?;
            staged.0.push(path);
            file.write_all(contents)?;
        }
        Ok(staged)
    }
}

pub(super) fn read_bounded(path: &Path, remaining: &mut u64) -> Option<Vec<u8>> {
    let metadata = path.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > *remaining {
        return None;
    }
    let mut contents = Vec::with_capacity(metadata.len() as usize);
    File::open(path)
        .ok()?
        .take(*remaining + 1)
        .read_to_end(&mut contents)
        .ok()?;
    *remaining = remaining.checked_sub(contents.len() as u64)?;
    Some(contents)
}

/// Only these input paths were created by this build. Drop them before a
/// clean attempt, including when staging encountered a project-owned file.
pub(super) struct Staged(Vec<PathBuf>);

impl Staged {
    pub(super) fn regenerated_in(&self, files: &Files) -> bool {
        self.0.iter().all(|path| {
            path.file_name()
                .is_some_and(|name| files.0.contains_key(name))
        })
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}
