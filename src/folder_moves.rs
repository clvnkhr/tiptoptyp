//! Track directory identity separately from user-facing paths. Bookmarks must
//! never prompt, mount volumes, or silently substitute another directory.
use crate::settings::AppSettings;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
type Bookmarks = BTreeMap<PathBuf, Locator>;
const KEY: &str = "tiptoptyp.workspace_bookmarks";

#[derive(Serialize, Deserialize)]
pub(crate) struct Locator {
    #[cfg(unix)]
    ino: u64,
    #[cfg(unix)]
    dev: u64,
    #[cfg(target_os = "macos")]
    bookmark: Vec<u8>,
}

#[cfg(target_os = "macos")]
fn bookmark(path: &Path) -> Option<Vec<u8>> {
    use objc2_foundation::{NSString, NSURL, NSURLBookmarkCreationOptions};
    let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
    Some(
        url.bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
            NSURLBookmarkCreationOptions::empty(),
            None,
            None,
        )
        .ok()?
        .to_vec(),
    )
}

impl Locator {
    pub(crate) fn capture(path: &Path) -> Option<Self> {
        let meta = path.symlink_metadata().ok()?;
        if !path.is_absolute() || !meta.is_dir() {
            return None;
        }
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Some(Self {
            #[cfg(unix)]
            ino: meta.ino(),
            #[cfg(unix)]
            dev: meta.dev(),
            #[cfg(target_os = "macos")]
            bookmark: bookmark(path)?,
        })
    }
    #[cfg(unix)]
    fn matches(&self, path: &Path) -> bool {
        use std::os::unix::fs::MetadataExt;
        path.symlink_metadata()
            .is_ok_and(|m| m.is_dir() && m.ino() == self.ino && m.dev() == self.dev)
    }
    #[cfg(target_os = "macos")]
    fn resolve(&self) -> Option<PathBuf> {
        use objc2_foundation::{NSData, NSURL, NSURLBookmarkResolutionOptions as Opt};
        let data = NSData::with_bytes(&self.bookmark);
        // SAFETY: Foundation permits a null out-parameter for staleness.
        let url = unsafe {
            NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
                &data,
                Opt::WithoutUI | Opt::WithoutMounting,
                None,
                std::ptr::null_mut(),
            )
        }
        .ok()?;
        let path = PathBuf::from(url.path()?.to_string());
        self.matches(&path).then_some(path)
    }
    pub(crate) fn moved(&self, old: &Path) -> Option<PathBuf> {
        #[cfg(unix)]
        {
            if self.matches(old) {
                return None;
            }
            #[cfg(target_os = "macos")]
            let resolved = self.resolve();
            #[cfg(not(target_os = "macos"))]
            let resolved = None;
            // A different folder at the old path can shadow a bookmark. Only
            // accept a same-parent fallback with the original device and inode.
            let path = resolved.or_else(|| {
                old.parent()?
                    .read_dir()
                    .ok()?
                    .take(4096)
                    .flatten()
                    .map(|e| e.path())
                    .find(|p| self.matches(p))
            })?;
            if path == old
                || path.components().any(|c| {
                    matches!(
                        c.as_os_str().to_str(),
                        Some(".Trash" | ".Trashes" | ".Trash-1000")
                    )
                })
            {
                return None;
            }
            Some(path)
        }
        #[cfg(not(unix))]
        {
            let _ = old;
            None
        }
    }
}

fn load(storage: &dyn eframe::Storage) -> Bookmarks {
    storage
        .get_string(KEY)
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
pub(crate) fn save(storage: &mut dyn eframe::Storage, roots: &[String]) {
    let mut previous = load(storage);
    let mut bookmarks = Bookmarks::new();
    for root in roots {
        let root = PathBuf::from(root);
        let old = previous.remove(&root);
        if let Some(locator) = Locator::capture(&root).or(old) {
            bookmarks.insert(root, locator);
        }
    }
    if bookmarks.is_empty() {
        storage.remove_string(KEY)
    } else if let Ok(s) = serde_json::to_string(&bookmarks) {
        storage.set_string(KEY, s)
    }
}
pub(crate) fn stored_moves(storage: &dyn eframe::Storage) -> Vec<(PathBuf, PathBuf)> {
    load(storage)
        .into_iter()
        .filter_map(|(path, locator)| locator.moved(&path).map(|to| (path, to)))
        .collect()
}
pub(crate) fn rebase(path: &mut PathBuf, old: &Path, new: &Path) {
    if let Ok(tail) = path.strip_prefix(old) {
        *path = if tail.as_os_str().is_empty() {
            new.to_owned()
        } else {
            new.join(tail)
        };
    }
}
impl AppSettings {
    pub(crate) fn relocate_folder(&mut self, old: &Path, new: &Path) {
        let replace = |s: &mut String| {
            let mut path = PathBuf::from(&*s);
            rebase(&mut path, old, new);
            *s = path.to_string_lossy().into_owned();
        };
        self.recent_workspaces.iter_mut().for_each(replace);
        self.last_opened_files = std::mem::take(&mut self.last_opened_files)
            .into_iter()
            .map(|(mut root, mut file)| {
                replace(&mut root);
                replace(&mut file);
                (root, file)
            })
            .collect();
        self.workspace_themes = std::mem::take(&mut self.workspace_themes)
            .into_iter()
            .map(|(mut root, theme)| {
                replace(&mut root);
                (root, theme)
            })
            .collect();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Memory(BTreeMap<String, String>);
    impl eframe::Storage for Memory {
        fn get_string(&self, k: &str) -> Option<String> {
            self.0.get(k).cloned()
        }
        fn set_string(&mut self, k: &str, v: String) {
            self.0.insert(k.into(), v);
        }
        fn remove_string(&mut self, k: &str) {
            self.0.remove(k);
        }
        fn flush(&mut self) {}
    }
    #[test]
    fn reopen_after_rename_tracks_identity_and_remembers_relative_file() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let (a, b) = (base.join("workspace"), base.join("renamed"));
        std::fs::create_dir(&a).unwrap();
        let mut settings = AppSettings::default();
        settings.remember_workspace(&a);
        settings.last_opened_files.insert(
            a.display().to_string(),
            a.join("paper.tex").display().to_string(),
        );
        let mut store = Memory::default();
        settings.save(&mut store).unwrap();
        std::fs::rename(&a, &b).unwrap();
        std::fs::create_dir(&a).unwrap();
        let restored = AppSettings::load(Some(&store)).unwrap();
        assert_eq!(
            restored.existing_recent_workspaces(),
            std::slice::from_ref(&b)
        );
        assert_eq!(
            restored.last_opened_files[&b.display().to_string()],
            b.join("paper.tex").display().to_string()
        );
    }
}
