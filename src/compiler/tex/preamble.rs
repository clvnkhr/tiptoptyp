//! Compile a prefix of a standard LaTeX preamble once per open document.
//! The ordinary build continues to own the bibliography and output graph.
use super::{auxiliary, biber, biblatex};
use crate::{private_workspace::PrivateWorkspace, process::OwnedChild};
use std::{
    ffi::OsStr,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    rc::Rc,
    time::{Duration, Instant},
};

const TOOL_VERSION: &str = "0.17.0";
const MAX_FORMAT: u64 = 64 * 1024 * 1024;
const PREPARATION_LIMIT: Duration = Duration::from_secs(15);
const NAME: &str = "tiptoptyp-preamble.fmt";
const INITIALIZE: &str = r"\begingroup
\catcode123=1 \catcode125=2 %
\global\let\TiptoptypDump\dump
\gdef\dump{\global\let\dump\TiptoptypDump}%
\endgroup
\input tectonic-format-latex.tex
\let\TiptoptypEncoding\encodingdefault
\def\encodingdefault{OT1}\fontencoding{OT1}\selectfont
";
const RESUME: &str = r"\begingroup
\catcode13=13 %
\long\gdef\TiptoptypSkipLine#1^^M{%
  \advance\TiptoptypLines by -1 %
  \ifnum\TiptoptypLines>0 %
    \let\TiptoptypNext\TiptoptypSkipLine
  \else
    \def\TiptoptypNext{\endgroup\normalfont}%
  \fi
  \TiptoptypNext%
}%
\endgroup
\def\TiptoptypResume{%
  \begingroup
  \catcode13=13 \catcode37=12 \catcode92=12 %
  \catcode94=12 \catcode123=12 \catcode125=12 %
  \TiptoptypSkipLine
}
\everyjob\expandafter{\the\everyjob\TiptoptypResume}
\dump
";

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Inputs {
    prefix: Box<str>,
    bundle: [u8; 64],
    biblatex: Option<[u8; 32]>,
}

impl Inputs {
    pub(super) fn read(
        source: &str,
        entry: &Path,
        package: Option<(&biblatex::Package, &Path)>,
    ) -> Option<Self> {
        let prefix = prefix(source)?;
        if !ordinary_directory(entry)? {
            return None;
        }
        Some(Self {
            prefix: prefix.into(),
            bundle: bundle_digest()?,
            biblatex: match package {
                Some((package, shadow)) => Some(package.stamp(shadow)?),
                None => None,
            },
        })
    }

    fn format_source(&self) -> String {
        // XeTeX can serialize classic font metrics and refuses to dump loaded
        // native font handles. Restore the encoding and select its normal font
        // in the actual document before running the rest of the preamble.
        let lines = self.prefix.bytes().filter(|byte| *byte == b'\n').count();
        // The format's startup hook skips the verified physical lines in the
        // main input. Named reads still see the original source, and TeX and
        // SyncTeX retain the original line numbers.
        format!(
            "{INITIALIZE}{}\\let\\encodingdefault\\TiptoptypEncoding\n\
             \\newcount\\TiptoptypLines\\TiptoptypLines={lines}\n{RESUME}",
            self.prefix
        )
    }
}

fn prefix(source: &str) -> Option<&str> {
    let mut class = false;
    let mut end = 0;
    for part in source.split_inclusive('\n').take(128) {
        let line = part.strip_suffix('\n')?;
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.contains(['\r', '\0']) || line.contains("^^") || line.trim_start().starts_with("%&")
        {
            return None;
        }
        end += part.len();
        if end > 16 * 1024 {
            return None;
        }
        let line = line
            .split_once('%')
            .map_or(line, |(code, _)| code)
            .trim_matches([' ', '\t']);
        if !line.is_ascii() {
            return None;
        }
        if line.is_empty() {
            continue;
        }
        if !class {
            let (options, name) = declaration(line, "\\documentclass")?;
            if !matches!(name, "article" | "report" | "book")
                || options.is_some_and(|options| !options.split(',').all(class_option))
            {
                return None;
            }
            class = true;
        } else {
            let (options, name) = declaration(line, "\\usepackage")?;
            if name == "biblatex" {
                return options
                    .is_none_or(|options| options.split(',').all(bibliography_option))
                    .then_some(&source[..end]);
            }
            if name == "geometry" {
                if !options.is_none_or(|options| options.split(',').all(absolute_margin)) {
                    return None;
                }
            } else if options.is_some()
                || !name
                    .split(',')
                    .all(|name| matches!(name.trim(), "amsmath" | "amssymb" | "amsthm"))
            {
                return None;
            }
        }
    }
    None
}

fn absolute_margin(option: &str) -> bool {
    let Some((key, length)) = option.split_once('=') else {
        return false;
    };
    // Physical lengths are independent of the temporary classic font used
    // while creating the format. Relative lengths and computed values have
    // to be evaluated in the normal document context.
    matches!(key.trim(), "margin" | "left" | "right" | "top" | "bottom")
        && ["mm", "cm", "in", "pt", "bp"]
            .into_iter()
            .find_map(|unit| length.trim().strip_suffix(unit))
            .is_some_and(|value| {
                value.len() <= 12
                    && value.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                    && value.parse::<f64>().is_ok()
            })
}

fn declaration<'a>(line: &'a str, command: &str) -> Option<(Option<&'a str>, &'a str)> {
    let arguments = line.strip_prefix(command)?.trim_start();
    let (options, name) = match arguments.strip_prefix('[') {
        Some(arguments) => {
            let (options, rest) = arguments.split_once(']')?;
            (Some(options), rest.trim())
        }
        None => (None, arguments),
    };
    let name = name.strip_prefix('{')?.strip_suffix('}')?;
    Some((options, name))
}

fn class_option(option: &str) -> bool {
    matches!(
        option.trim(),
        "a4paper"
            | "a5paper"
            | "b5paper"
            | "letterpaper"
            | "legalpaper"
            | "10pt"
            | "11pt"
            | "12pt"
            | "twoside"
            | "oneside"
            | "draft"
            | "final"
            | "landscape"
            | "onecolumn"
            | "twocolumn"
            | "openright"
            | "openany"
            | "titlepage"
            | "notitlepage"
            | "leqno"
            | "fleqn"
            | "openbib"
    )
}

fn bibliography_option(option: &str) -> bool {
    let Some((name, value)) = option.split_once('=') else {
        return false;
    };
    let value = value.trim();
    match name.trim() {
        "backend" => value == "biber",
        "style" | "bibstyle" | "citestyle" => matches!(
            value,
            "numeric"
                | "numeric-comp"
                | "alphabetic"
                | "alphabetic-verb"
                | "authoryear"
                | "authoryear-comp"
                | "authoryear-ibid"
                | "authoryear-icomp"
                | "authortitle"
                | "authortitle-comp"
                | "authortitle-ibid"
                | "authortitle-icomp"
                | "verbose"
                | "verbose-ibid"
                | "verbose-note"
                | "verbose-inote"
                | "verbose-trad1"
                | "verbose-trad2"
                | "verbose-trad3"
        ),
        "sorting" => matches!(
            value,
            "nty" | "nyt" | "nyvt" | "anyt" | "anyvt" | "ynt" | "ydnt" | "none"
        ),
        "maxbibnames" | "maxcitenames" | "minbibnames" | "mincitenames" | "maxnames"
        | "minnames" => value.parse::<u16>().is_ok(),
        "doi" | "url" | "eprint" | "isbn" | "giveninits" | "sortcites" | "backref" => {
            matches!(value, "true" | "false")
        }
        _ => false,
    }
}

fn ordinary_directory(entry: &Path) -> Option<bool> {
    for sibling in fs::read_dir(entry.parent()?).ok()? {
        let sibling = sibling.ok()?;
        let path = sibling.path();
        if path.file_name() == entry.file_name()
            || (sibling.file_type().ok()?.is_dir() && path.extension().is_none())
            || path.file_name().is_some_and(|name| {
                matches!(
                    name.to_str(),
                    Some(".git" | ".gitignore" | ".DS_Store" | "LICENSE")
                )
            })
        {
            continue;
        }
        if !matches!(
            path.extension()
                .and_then(OsStr::to_str)
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("bib" | "pdf" | "png" | "jpg" | "jpeg" | "svg" | "md" | "txt")
        ) {
            // Any project-local class, style, config, font or format must
            // take priority over the copies used by this isolated prefix.
            return Some(false);
        }
    }
    Some(true)
}

fn bundle_digest() -> Option<[u8; 64]> {
    if crate::toolchain::ToolKind::Tectonic.bundled_version() != TOOL_VERSION {
        return None;
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let (config, cache) = if cfg!(target_os = "macos") {
        (
            home.join("Library/Application Support/TectonicProject.Tectonic"),
            home.join("Library/Caches/TectonicProject.Tectonic"),
        )
    } else if cfg!(target_os = "linux") {
        let base = |variable, default: &str| {
            std::env::var_os(variable)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .unwrap_or_else(|| home.join(default))
                .join("tectonic")
        };
        (
            base("XDG_CONFIG_HOME", ".config"),
            base("XDG_CACHE_HOME", ".cache"),
        )
    } else {
        return None;
    };
    // The pinned CLI selects this content-addressed default bundle when no
    // user config is present. Commands selecting another format or bundle
    // are filtered by the caller.
    if !matches!(
        fs::symlink_metadata(config.join("config.toml")),
        Err(error) if error.kind() == io::ErrorKind::NotFound
    ) {
        return None;
    }
    let cache = std::env::var_os("TECTONIC_CACHE_DIR").map_or(cache, PathBuf::from);
    if !cache.is_absolute() {
        return None;
    }
    let identity = auxiliary::read_bounded(
        &cache.join(
            "bundles/hashes/https,58,,47,,47,relay.fullyjustified.net,47,default_bundle_v33.tar",
        ),
        &mut 65,
    )?;
    let digest: [u8; 64] = std::str::from_utf8(&identity)
        .ok()?
        .trim()
        .as_bytes()
        .try_into()
        .ok()?;
    digest.iter().all(u8::is_ascii_hexdigit).then_some(digest)
}

pub(super) struct Cache {
    inputs: Inputs,
    state: State,
}

enum State {
    Preparing(Preparation),
    Ready(Rc<Format>),
    Rejected,
}

struct Preparation {
    child: OwnedChild,
    format: Format,
    log: PathBuf,
    started: Instant,
}

struct Format {
    _directory: tempfile::TempDir,
    path: PathBuf,
    bin: PathBuf,
}

impl Cache {
    pub(super) fn prepare(
        inputs: Inputs,
        private: &PrivateWorkspace,
        entry: &Path,
        executable: &Path,
        package: Option<(&biblatex::Package, &Path)>,
    ) -> Self {
        let state = match Preparation::start(&inputs, private, entry, executable, package) {
            Ok(preparation) => State::Preparing(preparation),
            Err(_) => State::Rejected,
        };
        Self { inputs, state }
    }

    pub(super) fn matches(&self, inputs: &Inputs) -> bool {
        self.inputs == *inputs
    }

    pub(super) fn is_preparing(&self) -> bool {
        matches!(self.state, State::Preparing(_))
    }

    pub(super) fn poll(&mut self) {
        let State::Preparing(preparation) = &mut self.state else {
            return;
        };
        let valid_log = preparation
            .log
            .metadata()
            .is_ok_and(|meta| meta.len() <= super::MAX_LOG);
        let success = match preparation.child.try_wait() {
            Ok(None) if valid_log && preparation.started.elapsed() < PREPARATION_LIMIT => return,
            Ok(Some(status)) => valid_log && status.success(),
            _ => false,
        };
        let State::Preparing(preparation) = std::mem::replace(&mut self.state, State::Rejected)
        else {
            unreachable!();
        };
        if success && preparation.format.valid() && bundle_digest() == Some(self.inputs.bundle) {
            self.state = State::Ready(Rc::new(preparation.format));
        }
    }

    pub(super) fn stage(&self, entry: &Path) -> io::Result<Option<Staged>> {
        let State::Ready(format) = &self.state else {
            return Ok(None);
        };
        if !format.valid() {
            return Ok(None);
        }
        let path = entry.with_file_name(NAME);
        fs::hard_link(&format.path, &path)?;
        Ok(Some(Staged {
            path,
            bundle: self.inputs.bundle,
            format: format.clone(),
        }))
    }
}

impl Preparation {
    fn start(
        inputs: &Inputs,
        private: &PrivateWorkspace,
        entry: &Path,
        executable: &Path,
        package: Option<(&biblatex::Package, &Path)>,
    ) -> io::Result<Self> {
        let directory = private.temp_dir("tex-format-")?;
        let source = directory.path().join(entry.file_name().unwrap());
        fs::write(&source, inputs.format_source())?;
        if let Some((package, biber)) = package
            && (!package.stage(biber, directory.path())?
                || package.stamp(directory.path()) != inputs.biblatex)
        {
            return Err(io::Error::other(
                "Could not stage the BibLaTeX prefix inputs",
            ));
        }
        let bin = directory.path().join("bin");
        biber::install_replay_launcher(&bin)?;
        let output = directory.path().join("output");
        fs::create_dir(&output)?;
        let log = directory.path().join("format.log");
        let output_log = File::create(&log)?;
        let program = crate::bundled_payload::prepare_program(executable.as_os_str())?;
        let mut command = Command::new(program);
        command
            .current_dir(directory.path())
            .args(["-X", "--chatter", "minimal", "--color", "never", "compile"])
            .args([
                "--untrusted",
                "--only-cached",
                "--outfmt",
                "fmt",
                "--pass",
                "tex",
            ])
            .arg("--outdir")
            .arg(&output)
            .arg(&source)
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stderr(output_log.try_clone()?)
            .stdout(output_log);
        let child = OwnedChild::spawn(&mut command)?;
        let path = output
            .join(entry.file_name().unwrap())
            .with_extension("fmt");
        Ok(Self {
            child,
            format: Format {
                _directory: directory,
                path,
                bin,
            },
            log,
            started: Instant::now(),
        })
    }
}

impl Format {
    fn valid(&self) -> bool {
        self.path
            .symlink_metadata()
            .is_ok_and(|meta| meta.is_file() && (1..=MAX_FORMAT).contains(&meta.len()))
    }
}

pub(super) struct Staged {
    path: PathBuf,
    bundle: [u8; 64],
    format: Rc<Format>,
}

impl Staged {
    pub(super) fn name(&self) -> &OsStr {
        self.path.file_name().unwrap()
    }

    pub(super) fn current(&self) -> bool {
        bundle_digest() == Some(self.bundle)
    }

    pub(super) fn launcher(&self) -> &Path {
        &self.format.bin
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_reuse_to_a_complete_standard_prefix() {
        let head = concat!(
            "% !BIB program = biber\r\n",
            "\r\n",
            "\\documentclass[11pt,oneside]{article}% explanation\r\n",
            "\\usepackage[margin=1in,left=3.2cm]{geometry}\r\n",
            "\\usepackage{amsmath,amssymb}\r\n",
            "\\usepackage[backend=biber,style=alphabetic]{biblatex}\r\n",
        );
        let source = format!("{head}\\addbibresource{{references.bib}}\n\\begin{{document}}\n");
        assert_eq!(prefix(&source), Some(head));
        for change in [
            source.replace("{article}", "{local}"),
            source.replace("style=alphabetic", "style=my-style"),
            source.replace("{amsmath,amssymb}", "{amsmath,fontspec}"),
            source.replace("margin=1in", "margin=2em"),
            source.replace("margin=1in", "margin=\\textwidth"),
            source.replace("margin=1in", "driver=xetex"),
            source.replace(
                "\\usepackage[backend",
                "\\input{config}\n\\usepackage[backend",
            ),
            source.replace("% explanation", "% ^^M"),
            source.replacen("% !BIB program = biber", "%&different", 1),
            head.trim_end().to_owned(),
        ] {
            assert!(prefix(&change).is_none(), "{change:?}");
        }
    }

    #[test]
    fn local_preamble_overrides_take_priority_over_the_bundle() {
        let root = tempfile::tempdir().unwrap();
        let entry = root.path().join("main.tex");
        fs::write(&entry, "source").unwrap();
        fs::write(root.path().join("library.bib"), "bibliography").unwrap();
        fs::create_dir(root.path().join("chapters")).unwrap();
        assert_eq!(ordinary_directory(&entry), Some(true));
        for filename in [
            "expl3-code.tex",
            "article.cls",
            "logreq.def",
            "biblatex.bbx",
            "geometry.cfg",
        ] {
            let override_path = root.path().join(filename);
            fs::write(&override_path, "project-owned input").unwrap();
            assert_eq!(ordinary_directory(&entry), Some(false), "{filename}");
            fs::remove_file(override_path).unwrap();
        }
    }
}
