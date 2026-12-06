//! A compatible package set from the same TeX Live installation as Biber.
use crate::private_workspace::PrivateWorkspace;
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
    rc::Rc,
    time::SystemTime,
};

const MAX_PACKAGE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_PACKAGE_FILES: usize = 1024;
const PACKAGE_DIRECTORIES: [&str; 4] = ["", "bbx", "cbx", "lbx"];

pub(super) struct Package {
    installation: Installation,
    snapshot: tempfile::TempDir,
    snapshot_stamp: FileStamp,
    names: Vec<OsString>,
}

struct Installation {
    biber: PathBuf,
    version: String,
    directories: Vec<(PathBuf, Option<FileStamp>)>,
    files: Vec<(PathBuf, FileStamp)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    size: u64,
    modified: SystemTime,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}

impl FileStamp {
    fn read(path: &Path) -> io::Result<Self> {
        let metadata = path.metadata()?;
        Ok(Self {
            size: metadata.len(),
            modified: metadata.modified()?,
            #[cfg(unix)]
            identity: {
                use std::os::unix::fs::MetadataExt;
                (
                    metadata.dev(),
                    metadata.ino(),
                    metadata.ctime(),
                    metadata.ctime_nsec(),
                )
            },
        })
    }
}

pub(super) fn mismatch(line: &str) -> Option<((u16, u16), (u16, u16))> {
    let (_, versions) = line.split_once("Found biblatex control file version ")?;
    let (actual, expected) = versions.split_once(", expected version ")?;
    Some((protocol(actual)?, protocol(expected.trim_end_matches('.'))?))
}

fn protocol(value: &str) -> Option<(u16, u16)> {
    let (major, minor) = value.split_once('.')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

fn metadata(directory: &Path) -> Option<((u16, u16), String)> {
    let mut header = Vec::new();
    File::open(directory.join("biblatex.sty"))
        .ok()?
        .take(8192)
        .read_to_end(&mut header)
        .ok()?;
    let header = String::from_utf8_lossy(&header);
    let value = |prefix| {
        header.lines().find_map(|line| {
            line.strip_prefix(prefix)
                .and_then(|line| line.split_once('}'))
                .map(|(value, _)| value)
        })
    };
    Some((
        protocol(value("\\def\\blx@bcfversion{")?)?,
        value("\\def\\abx@version{")?.into(),
    ))
}

fn matching_installation(
    biber: &Path,
    log: &str,
) -> Option<(PathBuf, PathBuf, (u16, u16), String)> {
    let (actual, expected) = log.lines().find_map(mismatch)?;
    if expected == actual {
        return None;
    }
    let biber = biber.canonicalize().ok()?;
    // TeX Live places the binary under bin/<target> and its paired
    // packages under texmf-dist. This path is independent of PATH order.
    let bin = biber.parent()?.parent()?;
    if bin.file_name()? != "bin" {
        return None;
    }
    let directory = bin.parent()?.join("texmf-dist/tex/latex/biblatex");
    let (protocol, version) = metadata(&directory)?;
    (protocol == expected).then_some((biber, directory, protocol, version))
}

impl Package {
    pub(super) fn stage_matching(
        biber: &Path,
        log: &str,
        shadow: &Path,
        root: &Path,
    ) -> io::Result<Option<Rc<Self>>> {
        if shadow.join("biblatex.sty").symlink_metadata().is_ok() {
            return Ok(None);
        }
        let Some((biber, directory, protocol, version)) = matching_installation(biber, log) else {
            return Ok(None);
        };
        let installation = Installation::read(biber, version, &directory)?;
        // The retained package belongs to this open document. Each request
        // links its own mirror to these private, read-only package bytes.
        let snapshot = PrivateWorkspace::open(root)?.temp_dir("biblatex-cache-")?;
        let mut remaining = MAX_PACKAGE_BYTES;
        let mut names = Vec::new();
        for (source, stamp) in &installation.files {
            let name = source.file_name().unwrap();
            let target = snapshot.path().join(name);
            if copy_new(source, &target, stamp.size, &mut remaining)? {
                #[cfg(unix)]
                {
                    let mut permissions = target.metadata()?.permissions();
                    permissions.set_readonly(true);
                    fs::set_permissions(&target, permissions)?;
                }
                names.push(name.to_owned());
            }
        }
        if !installation.is_current()
            || !metadata(snapshot.path()).is_some_and(|(new_protocol, version)| {
                new_protocol == protocol && version == installation.version
            })
        {
            return Ok(None);
        }
        names.sort_unstable();
        let package = Self {
            installation,
            snapshot_stamp: FileStamp::read(snapshot.path())?,
            snapshot,
            names,
        };
        package.link_into(shadow)?;
        Ok(Some(Rc::new(package)))
    }

    pub(super) fn version(&self) -> &str {
        &self.installation.version
    }

    pub(super) fn stage(&self, biber: &Path, shadow: &Path) -> io::Result<bool> {
        if shadow.join("biblatex.sty").symlink_metadata().is_ok()
            || biber.canonicalize().ok().as_ref() != Some(&self.installation.biber)
            || !self.installation.is_current()
            || FileStamp::read(self.snapshot.path()).ok() != Some(self.snapshot_stamp)
        {
            return Ok(false);
        }
        self.link_into(shadow)?;
        Ok(true)
    }

    fn link_into(&self, shadow: &Path) -> io::Result<()> {
        let mut remaining = MAX_PACKAGE_BYTES;
        for name in &self.names {
            let source = self.snapshot.path().join(name);
            let target = shadow.join(name);
            // Hard links share only private read-only snapshots and never
            // overwrite a project-owned path. Windows keeps the copy path
            // because the read-only attribute interferes with removing links.
            #[cfg(unix)]
            match fs::hard_link(&source, &target) {
                Ok(()) => continue,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(_) => {}
            }
            copy_new(&source, &target, source.metadata()?.len(), &mut remaining)?;
        }
        Ok(())
    }

    pub(super) fn stamp(&self, shadow: &Path) -> Option<[u8; 32]> {
        let mut digest = Sha256::new();
        let mut remaining = MAX_PACKAGE_BYTES;
        let mut buffer = [0; 8192];
        for name in &self.names {
            let installed = shadow.join(name);
            let metadata = installed.symlink_metadata().ok()?;
            let size = metadata.len();
            if !metadata.is_file() {
                return None;
            }
            remaining = remaining.checked_sub(size)?;
            let name = name.to_str()?;
            // Hash the exact files the engine will read, including any
            // regular project-local overrides, without allocating their size.
            digest.update(name.len().to_le_bytes());
            digest.update(name);
            digest.update((size as usize).to_le_bytes());
            let mut file = File::open(installed).ok()?.take(size + 1);
            let mut read = 0;
            loop {
                let count = file.read(&mut buffer).ok()?;
                if count == 0 {
                    break;
                }
                read += count as u64;
                digest.update(&buffer[..count]);
            }
            if read != size {
                return None;
            }
        }
        Some(digest.finalize().into())
    }
}

fn copy_new(source: &Path, target: &Path, size: u64, remaining: &mut u64) -> io::Result<bool> {
    let mut output = match OpenOptions::new().write(true).create_new(true).open(target) {
        Ok(output) => output,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
        Err(error) => return Err(error),
    };
    let new_remaining = remaining
        .checked_sub(size)
        .ok_or_else(|| io::Error::other("The installed BibLaTeX package exceeds 16 MiB"))?;
    let written = io::copy(&mut File::open(source)?.take(size + 1), &mut output)?;
    if written != size {
        return Err(io::Error::other(
            "The installed BibLaTeX package changed during staging",
        ));
    }
    *remaining = new_remaining;
    Ok(true)
}

impl Installation {
    fn read(biber: PathBuf, version: String, directory: &Path) -> io::Result<Self> {
        let mut directories = Vec::new();
        let mut files = Vec::new();
        for group in PACKAGE_DIRECTORIES {
            let path = directory.join(group);
            let stamp = match FileStamp::read(&path) {
                Ok(stamp) => stamp,
                Err(error) if error.kind() == io::ErrorKind::NotFound && !group.is_empty() => {
                    directories.push((path, None));
                    continue;
                }
                Err(error) => return Err(error),
            };
            for entry in fs::read_dir(&path)? {
                let entry = entry?;
                if !entry.file_type()?.is_file()
                    || !matches!(
                        Path::new(&entry.file_name())
                            .extension()
                            .and_then(|extension| extension.to_str()),
                        Some("sty" | "def" | "bbx" | "cbx" | "lbx" | "dbx")
                    )
                {
                    continue;
                }
                if files.len() >= MAX_PACKAGE_FILES {
                    return Err(io::Error::other(
                        "The installed BibLaTeX package has too many files",
                    ));
                }
                let path = entry.path();
                let stamp = FileStamp::read(&path)?;
                files.push((path, stamp));
            }
            directories.push((path, Some(stamp)));
        }
        Ok(Self {
            biber,
            version,
            directories,
            files,
        })
    }

    fn is_current(&self) -> bool {
        self.directories
            .iter()
            .all(|(path, expected)| match FileStamp::read(path) {
                Ok(stamp) => Some(stamp) == *expected,
                Err(error) => expected.is_none() && error.kind() == io::ErrorKind::NotFound,
            })
            && self
                .files
                .iter()
                .all(|(path, stamp)| FileStamp::read(path).ok().as_ref() == Some(stamp))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MISMATCH: &str = "Found biblatex control file version 3.8, expected version 3.11.";

    fn installation(root: &Path) -> (PathBuf, PathBuf) {
        let tex_live = root.join("texlive");
        let biber = tex_live.join("bin/target/biber");
        fs::create_dir_all(biber.parent().unwrap()).unwrap();
        fs::write(&biber, "").unwrap();
        let directory = tex_live.join("texmf-dist/tex/latex/biblatex");
        fs::create_dir_all(directory.join("bbx")).unwrap();
        fs::write(
            directory.join("biblatex.sty"),
            "\\def\\abx@version{3.20}\n\\def\\blx@bcfversion{3.11}\n",
        )
        .unwrap();
        fs::write(directory.join("bbx/standard.bbx"), "installed style").unwrap();
        fs::write(directory.join("model.dbx"), "installed model").unwrap();
        (biber, directory)
    }

    #[cfg(unix)]
    #[test]
    fn compiled_document_shares_private_package_bytes_across_attempts() {
        use std::os::unix::fs::MetadataExt;

        let root = tempfile::tempdir().unwrap();
        let (biber, installed) = installation(root.path());
        let first = tempfile::tempdir_in(root.path()).unwrap();
        let second = tempfile::tempdir_in(root.path()).unwrap();
        fs::write(first.path().join("standard.bbx"), "project style").unwrap();

        let package = Package::stage_matching(&biber, MISMATCH, first.path(), root.path())
            .unwrap()
            .unwrap();
        let snapshot = package.snapshot.path().to_owned();
        let identity = |directory: &Path| {
            let metadata = fs::metadata(directory.join("biblatex.sty")).unwrap();
            (metadata.dev(), metadata.ino())
        };
        assert_eq!(identity(first.path()), identity(&snapshot));
        assert_ne!(identity(&installed), identity(&snapshot));
        assert!(
            fs::metadata(snapshot.join("biblatex.sty"))
                .unwrap()
                .permissions()
                .readonly()
        );
        assert_eq!(
            fs::read_to_string(first.path().join("standard.bbx")).unwrap(),
            "project style"
        );
        assert_eq!(
            fs::read_to_string(first.path().join("model.dbx")).unwrap(),
            "installed model"
        );
        assert!(package.stage(&biber, second.path()).unwrap());
        assert_eq!(identity(second.path()), identity(&snapshot));
        assert_ne!(package.stamp(first.path()), package.stamp(second.path()));

        // Releasing a finished or cancelled attempt leaves the retained
        // snapshot and another attempt's links alive.
        drop(first);
        assert!(package.stamp(second.path()).is_some());
        let retained = Rc::clone(&package);
        drop(package);
        assert!(snapshot.exists());
        drop(retained);
        assert!(!snapshot.exists());
        assert!(second.path().join("biblatex.sty").is_file());
    }

    #[test]
    fn changing_the_installation_rejects_reuse_without_touching_the_running_attempt() {
        let root = tempfile::tempdir().unwrap();
        let (biber, installed) = installation(root.path());
        let active = tempfile::tempdir_in(root.path()).unwrap();
        let next = tempfile::tempdir_in(root.path()).unwrap();
        let package = Package::stage_matching(&biber, MISMATCH, active.path(), root.path())
            .unwrap()
            .unwrap();

        let wrong_biber = biber.with_file_name("other-biber");
        fs::write(&wrong_biber, "").unwrap();
        assert!(!package.stage(&wrong_biber, next.path()).unwrap());

        // Change an installed style while keeping the package version the
        // same. The running compiler still reads the validated original bytes.
        fs::write(installed.join("bbx/standard.bbx"), "new style").unwrap();
        assert!(!package.stage(&biber, next.path()).unwrap());
        assert!(!next.path().join("biblatex.sty").exists());
        assert_eq!(
            fs::read_to_string(active.path().join("standard.bbx")).unwrap(),
            "installed style"
        );

        let refreshed = Package::stage_matching(&biber, MISMATCH, next.path(), root.path())
            .unwrap()
            .unwrap();
        assert_eq!(refreshed.version(), package.version());
        assert_eq!(
            fs::read_to_string(next.path().join("standard.bbx")).unwrap(),
            "new style"
        );
        assert_ne!(package.stamp(active.path()), refreshed.stamp(next.path()));
    }

    #[test]
    fn a_missing_cached_file_disables_reuse_before_staging() {
        let root = tempfile::tempdir().unwrap();
        let (biber, _) = installation(root.path());
        let active = tempfile::tempdir_in(root.path()).unwrap();
        let next = tempfile::tempdir_in(root.path()).unwrap();
        let package = Package::stage_matching(&biber, MISMATCH, active.path(), root.path())
            .unwrap()
            .unwrap();

        fs::remove_file(package.snapshot.path().join("standard.bbx")).unwrap();
        assert!(!package.stage(&biber, next.path()).unwrap());
        assert!(fs::read_dir(next.path()).unwrap().next().is_none());
        assert!(package.stamp(active.path()).is_some());
    }

    #[test]
    fn failed_staging_discards_its_private_package_snapshot() {
        let root = tempfile::tempdir().unwrap();
        let (biber, installed) = installation(root.path());
        let first = tempfile::tempdir_in(root.path()).unwrap();
        File::create(installed.join("large.sty"))
            .unwrap()
            .set_len(MAX_PACKAGE_BYTES + 1)
            .unwrap();

        let error = Package::stage_matching(&biber, MISMATCH, first.path(), root.path())
            .err()
            .expect("oversized packages must be rejected");
        assert!(error.to_string().contains("exceeds 16 MiB"));
        assert!(fs::read_dir(first.path()).unwrap().next().is_none());
        assert!(
            fs::read_dir(PrivateWorkspace::open(root.path()).unwrap().path())
                .unwrap()
                .next()
                .is_none()
        );
    }
}
