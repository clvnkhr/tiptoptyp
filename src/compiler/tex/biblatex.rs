//! A compatible package set from the same TeX Live installation as Biber.
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
};

const MAX_PACKAGE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug)]
pub(super) struct Package {
    biber: PathBuf,
    directory: PathBuf,
    protocol: (u16, u16),
    version: String,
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

impl Package {
    pub(super) fn matching(biber: &Path, log: &str) -> Option<Self> {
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
        (protocol == expected).then_some(Self {
            biber,
            directory,
            protocol,
            version,
        })
    }

    pub(super) fn version(&self) -> &str {
        &self.version
    }

    pub(super) fn stage(&self, biber: &Path, shadow: &Path) -> io::Result<bool> {
        if shadow.join("biblatex.sty").symlink_metadata().is_ok()
            || biber.canonicalize().ok().as_ref() != Some(&self.biber)
            || !metadata(&self.directory).is_some_and(|(protocol, version)| {
                protocol == self.protocol && version == self.version
            })
        {
            return Ok(false);
        }
        let mut remaining_bytes = MAX_PACKAGE_BYTES;
        for source in self.files()? {
            // Preserve project-local styles, including those represented by
            // a symlink in the mirror. The installed package stays read-only.
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(shadow.join(source.file_name().unwrap()))
            {
                Ok(mut output) => {
                    let written = io::copy(
                        &mut File::open(&source)?.take(remaining_bytes + 1),
                        &mut output,
                    )?;
                    remaining_bytes = remaining_bytes.checked_sub(written).ok_or_else(|| {
                        io::Error::other("The installed BibLaTeX package exceeds 16 MiB")
                    })?;
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Ok(true)
    }

    pub(super) fn stamp(&self, shadow: &Path) -> Option<[u8; 32]> {
        let mut files = self.files().ok()?;
        files.sort_unstable();
        let mut digest = Sha256::new();
        let mut remaining = MAX_PACKAGE_BYTES;
        for path in files {
            let name = path.file_name()?.to_str()?;
            let installed = shadow.join(name);
            if !installed.symlink_metadata().ok()?.is_file() {
                return None;
            }
            // Hash the exact private copies the engine will read. A concurrent
            // update of the installation cannot change these bytes.
            let data = super::auxiliary::read_bounded(&installed, &mut remaining)?;
            digest.update(name.len().to_le_bytes());
            digest.update(name);
            digest.update(data.len().to_le_bytes());
            digest.update(data);
        }
        Some(digest.finalize().into())
    }

    fn files(&self) -> io::Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        for directory in ["", "bbx", "cbx", "lbx"] {
            let entries = match fs::read_dir(self.directory.join(directory)) {
                Ok(entries) => entries,
                Err(error) if error.kind() == io::ErrorKind::NotFound && !directory.is_empty() => {
                    continue;
                }
                Err(error) => return Err(error),
            };
            for entry in entries {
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
                files.push(entry.path());
            }
        }
        Ok(files)
    }
}
