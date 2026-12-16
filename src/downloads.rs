//! Only installed payloads are removable. Never remove a custom model folder,
//! GitHub configuration, shared package caches or an installation lock.
use crate::{diagnostic_fix, liquid_runtime, ltex_resources};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Grammar(PathBuf),
    Fix,
    Github,
    Ltex { current: bool, active: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    path: PathBuf,
    modified: SystemTime,
    bytes: u64,
    #[cfg(unix)]
    id: (u64, u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Item {
    pub(crate) label: String,
    pub(crate) root: PathBuf,
    kind: Kind,
    files: Vec<FileStamp>,
}

#[derive(Default)]
pub(crate) struct Inventory {
    pub(crate) items: Vec<Item>,
    pub(crate) errors: Vec<String>,
}

fn error(e: impl std::fmt::Display) -> String {
    format!("Cannot access downloaded resources. {e}")
}

fn entries(root: &Path) -> Result<Vec<fs::DirEntry>, String> {
    match fs::read_dir(root) {
        Ok(list) => list.collect::<io::Result<_>>().map_err(error),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(error(e)),
    }
}

fn directories(root: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut dirs = Vec::new();
    for entry in entries(root)? {
        if entry.file_type().map_err(error)?.is_dir()
            && let Ok(name) = entry.file_name().into_string()
        {
            dirs.push((name, entry.path()));
        }
    }
    dirs.sort();
    Ok(dirs)
}

// The approved base can itself be a user-selected directory. Do not follow
// symlinks in the path from it to the payload, even on the second scan.
fn check_path(base: &Path, path: &Path) -> Result<(), String> {
    if !base.is_absolute() || !path.starts_with(base) {
        return Err("Invalid download path.".into());
    }
    for parent in path.ancestors() {
        match fs::symlink_metadata(parent) {
            Ok(m) if !m.is_dir() => {
                return Err(format!("Expected a real directory at {}", parent.display()));
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(error(e)),
            _ => {}
        }
        if parent == base {
            break;
        }
    }
    Ok(())
}

fn stamp(path: PathBuf, meta: fs::Metadata) -> Result<FileStamp, String> {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt as _;
    Ok(FileStamp {
        path,
        bytes: meta.len(),
        modified: meta.modified().map_err(error)?,
        #[cfg(unix)]
        id: (meta.dev(), meta.ino()),
    })
}

// Java contains symbolic links. Record the link itself, never its target.
fn generation_files(root: &Path, files: &mut Vec<FileStamp>, depth: usize) -> Result<(), String> {
    if depth > 32 {
        return Err("Unexpected LTeX+ installation depth.".into());
    }
    for entry in entries(root)? {
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(error)?;
        if meta.is_dir() {
            generation_files(&path, files, depth + 1)?;
        } else if meta.is_file() || meta.is_symlink() {
            files.push(stamp(path, meta)?);
        } else {
            return Err("Unexpected file in the LTeX+ cache.".into());
        }
        if files.len() > 100_000 {
            return Err("Unexpectedly large LTeX+ inventory.".into());
        }
    }
    Ok(())
}

impl Item {
    fn inspect(
        base: &Path,
        root: PathBuf,
        label: String,
        kind: Kind,
        paths: Vec<PathBuf>,
    ) -> Result<Option<Self>, String> {
        check_path(base, &root)?;
        let mut files = Vec::new();
        if let Kind::Ltex { .. } = kind {
            if !fs::symlink_metadata(root.join(".complete.json")).is_ok_and(|m| m.is_file()) {
                return Ok(None);
            }
            generation_files(&root, &mut files, 0)?;
        } else {
            for rel in paths {
                if !rel
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
                {
                    return Err("Invalid download filename.".into());
                }
                let path = root.join(rel);
                check_path(&root, path.parent().unwrap())?;
                match fs::symlink_metadata(&path) {
                    Ok(meta) if meta.is_file() => files.push(stamp(path, meta)?),
                    Ok(_) => return Err(format!("Unexpected download type at {}", path.display())),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                    Err(e) => return Err(error(e)),
                }
            }
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok((!files.is_empty()).then_some(Self {
            label,
            root,
            kind,
            files,
        }))
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.files.iter().map(|f| f.bytes).sum()
    }
    pub(crate) fn previous_installation(&self) -> Option<SystemTime> {
        if !matches!(self.kind, Kind::Ltex { .. }) || self.active_ltex() {
            return None;
        }
        self.files
            .iter()
            .find(|file| file.path.ends_with(".complete.json"))
            .map(|file| file.modified)
    }
    pub(crate) fn active_ltex(&self) -> bool {
        matches!(
            self.kind,
            Kind::Ltex {
                current: true,
                active: true
            }
        )
    }
    pub(crate) fn remove(&self, custom: &str, ltex_enabled: bool) -> Result<(), String> {
        if self.active_ltex() && ltex_enabled {
            return Err("Turn off LTeX+ before deleting the active copy.".into());
        }
        self.remove_at(&application_data()?, custom)
    }

    fn remove_at(&self, data: &Path, custom: &str) -> Result<(), String> {
        let parent = self.root.parent().ok_or("Invalid resource location.")?;
        let base = match &self.kind {
            Kind::Grammar(dir) => dir.as_path(),
            Kind::Fix => parent.parent().ok_or("Invalid model path.")?,
            _ => data,
        };
        check_path(base, &self.root)?;
        let remove = || {
            // Rebuild from trusted catalogs while holding the installer lock.
            // A changed folder, generation, file or active pointer needs a new
            // user decision, even if the replacement has exactly the same size.
            let current = Inventory::scan_at(data, custom);
            if !current.items.contains(self) {
                return Err("The download changed. Refresh and review it again.".into());
            }
            if let Kind::Ltex { active, .. } = self.kind {
                if active {
                    fs::remove_file(parent.join("active.json")).map_err(error)?;
                }
                fs::remove_dir_all(&self.root).map_err(error)?;
            } else {
                for file in &self.files {
                    check_path(base, file.path.parent().unwrap())?;
                    fs::remove_file(&file.path).map_err(error)?;
                }
            }
            Ok(())
        };
        match &self.kind {
            Kind::Grammar(dir) => liquid_runtime::while_unloaded(dir, remove),
            Kind::Fix => diagnostic_fix::while_unloaded(&self.root, remove),
            Kind::Github => crate::resource_lock::try_with_resource(&self.root, || {
                remove().map_err(io::Error::other)
            })
            .map_err(error),
            Kind::Ltex { .. } => ltex_resources::with_setup_lock(parent, remove),
        }
    }
}

impl Inventory {
    pub(crate) fn scan(custom: &str) -> Result<Self, String> {
        Ok(Self::scan_at(&application_data()?, custom))
    }

    fn scan_at(data: &Path, custom: &str) -> Self {
        let mut result = Self::default();
        let default = data.join("liquid");
        let mut roots = vec![default.clone()];
        if !custom.trim().is_empty() && Path::new(custom.trim()) != default {
            roots.push(PathBuf::from(custom.trim()));
        }
        for dir in roots {
            for scan in [
                liquid_runtime::downloaded_files().and_then(|files| {
                    Item::inspect(
                        &dir,
                        dir.join("onnxruntime")
                            .join(liquid_runtime::manifest::MODEL_ID),
                        "Liquid · Grammar".into(),
                        Kind::Grammar(dir.clone()),
                        files,
                    )
                }),
                diagnostic_fix::downloaded_files().and_then(|files| {
                    Item::inspect(
                        &dir,
                        dir.join("foundation").join(diagnostic_fix::MODEL_ID),
                        format!("{} · Fix suggestions", diagnostic_fix::MODEL_LABEL),
                        Kind::Fix,
                        files,
                    )
                }),
            ] {
                match scan {
                    Ok(Some(item)) => result.items.push(item),
                    Ok(None) => (),
                    Err(e) => result.errors.push(e),
                }
            }
        }
        for (folder, ltex) in [("github/cli", false), ("ltex", true)] {
            if let Err(e) = result.versions(data, &data.join(folder), ltex) {
                result.errors.push(e)
            }
        }
        result.items.sort_by_key(|item| {
            (
                std::cmp::Reverse(item.active_ltex()),
                std::cmp::Reverse(item.previous_installation()),
            )
        });
        result
    }

    fn versions(&mut self, data: &Path, root: &Path, ltex: bool) -> Result<(), String> {
        check_path(data, root)?;
        for (version, dir) in directories(root)? {
            if version.split('.').count() != 3
                || !version.split('.').all(|n| n.parse::<u32>().is_ok())
            {
                continue;
            }
            for (target, dir) in directories(&dir)? {
                if !target.contains('-') {
                    continue;
                }
                if ltex {
                    self.generations(data, &dir, &version, &target, None)?;
                    for (jdk, folder) in directories(&dir)? {
                        if jdk.starts_with("jdk-") {
                            self.generations(data, &folder, &version, &target, Some(&jdk))?;
                        }
                    }
                } else if let Some(item) = Item::inspect(
                    data,
                    dir,
                    format!("GitHub CLI {version}"),
                    Kind::Github,
                    vec!["gh".into(), "gh.exe".into(), "LICENSE".into()],
                )? {
                    self.items.push(item);
                }
            }
        }
        Ok(())
    }
    fn generations(
        &mut self,
        data: &Path,
        root: &Path,
        version: &str,
        target: &str,
        jdk: Option<&str>,
    ) -> Result<(), String> {
        let current = version == ltex_resources::manifest::VERSION
            && target == crate::toolchain::target_triple()
            && jdk == Some(ltex_resources::manifest::JDK_DIRECTORY);
        let selected = ltex_resources::active_generation(root);
        for (name, dir) in directories(root)? {
            if !ltex_resources::generation_name(&name) {
                continue;
            }
            let active = selected.as_ref() == Some(&name);
            let state = if current && active {
                "active"
            } else {
                "previous"
            };
            if let Some(item) = Item::inspect(
                data,
                dir,
                format!("LTeX+ {version} and Java · {state}"),
                Kind::Ltex { current, active },
                vec![],
            )? {
                self.items.push(item);
            }
        }
        Ok(())
    }
}

pub(crate) fn application_data() -> Result<PathBuf, String> {
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support"));
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    base.filter(|p| p.is_absolute())
        .map(|p| p.join("dev.tiptoptyp.editor"))
        .ok_or_else(|| "Cannot find the application data folder.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(root: &Path, path: &str) -> PathBuf {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"fixture").unwrap();
        path
    }

    #[test]
    fn only_remove_catalog_files_inside_the_chosen_model_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let custom = tmp.path().join("models");
        let data = tmp.path().join("data");
        let folder = custom.to_str().unwrap();
        let model = custom.join("foundation").join(diagnostic_fix::MODEL_ID);
        let payload = setup(&model, "model.gguf");
        let personal = setup(&model, "notes.tex");
        let unrelated = setup(&custom, "model.gguf");
        let inventory = Inventory::scan_at(&data, folder);
        assert!(inventory.errors.is_empty(), "{:?}", inventory.errors);
        assert_eq!(inventory.items.len(), 1);
        let item = &inventory.items[0];
        assert_eq!(item.bytes(), 7);
        assert!(item.remove_at(&data, "").is_err());
        let lock = fs::File::open(model.join("setup.lock")).unwrap();
        lock.try_lock().unwrap();
        assert!(item.remove_at(&data, folder).is_err());
        assert!(payload.is_file());
        drop(lock);
        fs::write(&payload, b"replaced model").unwrap();
        assert!(item.remove_at(&data, folder).is_err());
        assert!(payload.is_file());
        Inventory::scan_at(&data, folder).items[0]
            .remove_at(&data, folder)
            .unwrap();
        assert!(!payload.exists());
        assert!(personal.is_file() && unrelated.is_file() && model.join("setup.lock").is_file());
    }

    #[test]
    fn helpers_are_independent_and_sign_in_is_preserved() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        let grammar = data
            .join("liquid/onnxruntime")
            .join(liquid_runtime::manifest::MODEL_ID);
        let tokenizer = setup(&grammar, "tokenizer.json");
        let auth = setup(data, "github/auth/hosts.yml");
        let gh = setup(data, "github/cli/2.105.0/aarch64-apple-darwin/gh");
        let file = setup(data, "github/cli/2.105.0/aarch64-apple-darwin/notes");
        let items = Inventory::scan_at(data, "").items;
        assert_eq!(items.len(), 2);
        items[0].remove_at(data, "").unwrap();
        assert!(gh.exists() && !tokenizer.exists());
        items[1].remove_at(data, "").unwrap();
        assert!(!gh.exists());
        assert!(auth.exists() && file.exists());
    }

    #[test]
    fn old_and_current_java_installations_have_independent_confirmations() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        let old = setup(
            data,
            "ltex/18.7.0/aarch64-apple-darwin/generation-old/.complete.json",
        );
        let root = data
            .join("ltex")
            .join(ltex_resources::manifest::VERSION)
            .join(crate::toolchain::target_triple())
            .join(ltex_resources::manifest::JDK_DIRECTORY);
        let previous = setup(&root, "generation-1/.complete.json");
        let current = setup(&root, "generation-2/.complete.json");
        let pointer = root.join("active.json");
        fs::write(&pointer, r#"{"generation":"generation-2"}"#).unwrap();
        let result = Inventory::scan_at(data, "");
        assert_eq!(result.items.len(), 3);
        let active = result.items.iter().find(|item| item.active_ltex()).unwrap();
        assert!(active.remove("", true).is_err());
        for item in &result.items {
            if !item.active_ltex() {
                item.remove_at(data, "").unwrap();
            }
        }
        assert!(pointer.exists() && current.exists() && !previous.exists() && !old.exists());
        active.remove_at(data, "").unwrap();
        assert!(!pointer.exists() && !current.exists());
    }

    #[test]
    #[cfg(unix)]
    fn replacing_a_parent_with_a_symlink_never_follows_it() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        let original = data.join("github/cli/2.106.0/aarch64-apple-darwin");
        setup(&original, "gh");
        let snapshot = Inventory::scan_at(data, "");
        let moved = data.join("moved");
        fs::rename(&original, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &original).unwrap();
        assert!(snapshot.items[0].remove_at(data, "").is_err());
        assert!(moved.join("gh").exists());
        assert!(Inventory::scan_at(data, "").items.is_empty());
    }
}
