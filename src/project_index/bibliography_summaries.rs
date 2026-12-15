//! Citation metadata read on the project worker alongside resolved TeX inputs.
use std::{collections::HashMap, fs, io::Read, path::Path, sync::Arc};

const MAX_PROJECT_BIB_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Citation {
    pub path: Arc<Path>,
    pub line: usize,
    pub summary: Option<Arc<str>>,
}

pub(super) struct Catalog {
    budget: usize,
    // An unparsed database might contain duplicate keys. Keep its path in
    // Explorer even when its contents prevent publishing citation hints.
    entries: Option<HashMap<String, Option<Citation>>>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self {
            budget: MAX_PROJECT_BIB_BYTES,
            entries: Some(HashMap::new()),
        }
    }
}

impl Catalog {
    pub(super) fn record(&mut self, path: &Path, buffered: Option<&str>) {
        if self.entries.is_some() && self.read_database(path, buffered).is_none() {
            self.entries = None;
        }
    }

    fn read_database(&mut self, path: &Path, buffered: Option<&str>) -> Option<()> {
        let mut disk_source = String::new();
        let source = if let Some(buffered) = buffered {
            buffered
        } else {
            let file = fs::File::open(path).ok()?;
            let metadata = file.metadata().ok()?;
            if !metadata.is_file() || metadata.len() > self.budget as u64 {
                return None;
            }
            file.take(self.budget as u64 + 1)
                .read_to_string(&mut disk_source)
                .ok()?;
            &disk_source
        };
        self.budget = self.budget.checked_sub(source.len())?;
        let entries = self.entries.as_mut()?;
        let path = Arc::<Path>::from(path);
        for (key, line, summary) in
            crate::citation_import::bibtex::citation_summaries(source).ok()?
        {
            entries
                .entry(key)
                .and_modify(|value| *value = None)
                .or_insert_with(|| {
                    Some(Citation {
                        path: path.clone(),
                        line,
                        summary,
                    })
                });
        }
        Some(())
    }

    pub(super) fn finish(self) -> HashMap<String, Citation> {
        self.entries
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(key, citation)| Some((key, citation?)))
            .collect()
    }
}
