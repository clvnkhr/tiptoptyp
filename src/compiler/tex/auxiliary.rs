//! Bounded, compiler-owned input for the next Tectonic build of an open tab.
use std::{
    collections::{BTreeMap, HashSet},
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

    pub(super) fn main_aux(&self, pdf: &Path) -> Option<&[u8]> {
        self.0
            .get(pdf.with_extension("aux").file_name()?)
            .map(Vec::as_slice)
    }
}

/// Follow literal LaTeX include records within this attempt's output only.
/// A retained Tectonic root auxiliary has already been read for replay.
pub(super) fn compiled_labels(
    pdf: &Path,
    main: Option<&[u8]>,
) -> Option<crate::tex::labels::CompiledLabels> {
    use crate::tex::labels::{AuxRecord, CompiledLabels, aux_record};

    let output = pdf.parent()?;
    let main_aux = pdf.with_extension("aux");
    let mut bytes_remaining = MAX_BYTES;
    let mut seen = HashSet::new();
    let mut paths = vec![main_aux.clone()];
    let mut labels = CompiledLabels::default();
    let mut canonical_output = None;
    while let Some(path) = paths.pop() {
        let contents = if path == main_aux {
            if !seen.insert(path.clone()) {
                continue;
            }
            match main {
                Some(data) => {
                    bytes_remaining = bytes_remaining.checked_sub(data.len() as u64)?;
                    std::borrow::Cow::Borrowed(data)
                }
                None => std::borrow::Cow::Owned(read_bounded(&path, &mut bytes_remaining)?),
            }
        } else {
            let canonical_output = canonical_output.get_or_insert_with(|| fs::canonicalize(output));
            let path = fs::canonicalize(path).ok()?;
            let canonical_output = canonical_output.as_ref().ok()?;
            if !path.starts_with(canonical_output) {
                return None;
            }
            if path == canonical_output.join(main_aux.file_name()?) {
                continue;
            }
            if !seen.insert(path.clone()) {
                continue;
            }
            std::borrow::Cow::Owned(read_bounded(&path, &mut bytes_remaining)?)
        };
        if seen.len() > MAX_OUTPUTS {
            return None;
        }
        for record in String::from_utf8_lossy(&contents)
            .lines()
            .filter_map(aux_record)
        {
            match record {
                AuxRecord::Label(key, label) => labels.record(key, label),
                AuxRecord::MathtoolsReference(key) => labels.record_mathtools_reference(key),
                AuxRecord::Input(relative) => {
                    let path = Path::new(relative);
                    if path.extension().is_none_or(|ext| ext != "aux")
                        || !path
                            .components()
                            .all(|part| matches!(part, std::path::Component::Normal(_)))
                        || paths.len() >= MAX_OUTPUTS
                    {
                        return None;
                    }
                    paths.push(output.join(path));
                }
            }
        }
    }
    (!labels.is_empty()).then_some(labels)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiled_labels_follow_only_the_current_attempts_private_auxiliaries() {
        use crate::tex::labels::{Kind, MathtoolsOptions};

        let attempt = tempfile::tempdir().unwrap();
        let output = attempt.path().join("out");
        fs::create_dir_all(output.join("chapters")).unwrap();
        let main = br"\newlabel{root}{{A}{2}{}{}{}}
\@input{chapters/first.aux}";
        fs::write(
            output.join("chapters/first.aux"),
            br"\@input{main.aux}
\newlabel{chapter}{{A.1}{2}{}{}{}}
\newlabel{equation:used}{{A.2}{2}{}{equation.A.2}{}}
\newlabel{equation:hidden}{{A.2}{2}{}{equation.A.2}{}}
\MT@newlabel{equation:used}",
        )
        .unwrap();
        let pdf = output.join("main.pdf");
        let labels = compiled_labels(&pdf, Some(main)).unwrap();
        assert_eq!(labels.get("root").unwrap().number, "A");
        assert_eq!(labels.get("chapter").unwrap().number, "A.1");
        let mut options = MathtoolsOptions::default();
        options.observe("showonlyrefs");
        assert_eq!(
            labels
                .displayed("equation:used", Some(Kind::Equation), options)
                .unwrap()
                .number,
            "A.2"
        );
        assert!(
            labels
                .displayed("equation:hidden", Some(Kind::Equation), options)
                .is_none()
        );
        fs::write(
            attempt.path().join("outside.aux"),
            br"\newlabel{outside}{{1}{1}}",
        )
        .unwrap();
        assert!(compiled_labels(&pdf, Some(br"\@input{../outside.aux}")).is_none());
    }
}
