//! Replay successful Biber output only at the boundary where Tectonic supplies
//! the exact control file and data to its external tool.
use super::auxiliary::read_bounded;
use crate::process::OwnedChild;
use quick_xml::{Reader, events::Event, name::QName};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read},
    path::Path,
    process::{Command, Stdio},
    rc::Rc,
    time::{Duration, Instant},
};

const MAX_BYTES: u64 = 4 * 1024 * 1024;
const MAX_PROBE_BYTES: usize = 16 * 1024;
const MAX_PROBE_PER_FILE: usize = 4 * 1024;
const LOOKUP_LIMIT: Duration = Duration::from_secs(2);
const CONFIG_LOOKUP: &str = include_str!("biber-config-probe.sh");

pub(super) struct Output {
    control: Vec<u8>,
    data: BTreeMap<String, Vec<u8>>,
    bibliography: Vec<u8>,
    log: Vec<u8>,
}

pub(super) struct Job {
    directory: tempfile::TempDir,
    seed: Option<Rc<Output>>,
    lookup: Option<Lookup>,
}

enum Lookup {
    Running {
        child: OwnedChild,
        _directory: tempfile::TempDir,
        started: Instant,
    },
    Finished {
        absent: bool,
    },
}

pub(super) enum Outcome {
    Reused(Rc<Output>),
    Completed(Rc<Output>),
    Unavailable,
}

pub(super) fn install_replay_launcher(bin: &Path) -> io::Result<()> {
    fs::create_dir(bin)?;
    let launcher = bin.join("biber");
    fs::write(&launcher, include_str!("biber-replay.sh"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(launcher, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

impl Job {
    pub(super) fn prepare(
        output: &Path,
        entry: &Path,
        program: &Path,
        seed: Option<&Rc<Output>>,
        reuse_only: bool,
    ) -> io::Result<Option<Self>> {
        if !cfg!(unix) {
            return Ok(None);
        }
        let Some(stem) = entry
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|stem| literal_name(stem))
        else {
            return Ok(None);
        };
        let directory = tempfile::Builder::new()
            .prefix("biber-job-")
            .tempdir_in(output.parent().unwrap())?;
        let program = if reuse_only {
            program
        } else {
            &crate::tex::tools::biber_launcher(program, &directory.path().join("bootstrap"))?
        };
        let Some(program) = program.to_str() else {
            return Ok(None);
        };
        let Some(state) = directory.path().to_str() else {
            return Ok(None);
        };
        let quote = |value: &str| shlex::try_quote(value).map(|value| value.into_owned());
        let (Ok(program), Ok(state), Ok(stem)) = (quote(program), quote(state), quote(stem)) else {
            return Ok(None);
        };
        let script = format!(
            "#!/bin/sh\nprogram={program}\nstate={state}\njob={stem}\nreuse_only={reuse_only}\n{CONFIG_LOOKUP}\n{}",
            include_str!("biber-job.sh")
        );
        let launcher = directory.path().join("biber");
        fs::write(&launcher, script)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(launcher, fs::Permissions::from_mode(0o700))?;
        }
        if let Some(seed) = seed {
            seed.stage(&directory.path().join("seed"))?;
        }
        Ok(Some(Self {
            directory,
            seed: seed.cloned(),
            lookup: None,
        }))
    }

    pub(super) fn start_lookup(&mut self, command: &Command) {
        // The bundled CLI creates Biber's working directory in the system
        // temp directory. Its ordinary lookup can be started in an empty
        // sibling while XeTeX runs. The launcher checks the actual working
        // directory before relying on this process.
        if !cfg!(unix)
            || std::env::vars_os().any(|(name, _)| {
                let name = name.to_string_lossy();
                ["TEX", "KPSE", "KPATHSEA", "SELFAUTO"]
                    .iter()
                    .any(|prefix| name.starts_with(prefix))
            })
        {
            return;
        }
        self.lookup = self.lookup_in_sibling(command).ok();
    }

    pub(super) fn use_replay_launcher(&self, command: &mut Command, bin: &Path) -> io::Result<()> {
        let path = command
            .get_envs()
            .find_map(|(name, value)| (name == "PATH").then_some(value).flatten())
            .ok_or_else(|| io::Error::other("Missing Biber PATH"))?;
        let paths = std::iter::once(bin.to_owned()).chain(std::env::split_paths(path));
        let path = std::env::join_paths(paths).map_err(io::Error::other)?;
        command
            .env("PATH", path)
            .env("TIPTOPTYP_BIBER_REPLAY_JOB", self.directory.path());
        Ok(())
    }

    fn lookup_in_sibling(&self, command: &Command) -> io::Result<Lookup> {
        let path = command
            .get_envs()
            .find_map(|(name, value)| (name == "PATH").then_some(value).flatten())
            .ok_or_else(|| io::Error::other("Missing Biber PATH"))?;
        let mut paths = std::env::split_paths(path);
        if paths.next().as_deref() != Some(self.bin()) {
            return Err(io::Error::other("Unexpected Biber launcher PATH"));
        }
        let paths: Vec<_> = paths.collect();
        if paths.iter().any(|path| !path.is_absolute()) {
            return Err(io::Error::other("Relative Biber PATH"));
        }
        let path = std::env::join_paths(paths).map_err(io::Error::other)?;
        let parent = std::env::temp_dir().canonicalize()?;
        let directory = tempfile::tempdir_in(&parent)?;
        let mut probe = Command::new("/bin/sh");
        probe
            .arg("-c")
            .arg(format!("{CONFIG_LOOKUP}\nlookup_absent"))
            .current_dir(directory.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for (name, value) in command.get_envs() {
            if let Some(value) = value {
                probe.env(name, value);
            } else {
                probe.env_remove(name);
            }
        }
        probe.env("PATH", path);
        let child = OwnedChild::spawn(&mut probe)?;
        let parent = parent
            .to_str()
            .filter(|path| !path.contains('\n'))
            .ok_or_else(|| io::Error::other("Unsupported Biber temporary directory"))?;
        fs::write(
            self.directory.path().join("lookup-parent"),
            format!("{parent}\n"),
        )?;
        Ok(Lookup::Running {
            child,
            _directory: directory,
            started: Instant::now(),
        })
    }

    pub(super) fn lookup_pending(&mut self) -> bool {
        if !self.directory.path().join("reused-with-lookup").is_file() {
            return false;
        }
        let Some(Lookup::Running { child, started, .. }) = &mut self.lookup else {
            return false;
        };
        let absent = match child.try_wait() {
            Ok(None) if started.elapsed() < LOOKUP_LIMIT => return true,
            Ok(Some(status)) => status.success(),
            _ => false,
        };
        self.lookup = Some(Lookup::Finished { absent });
        false
    }

    pub(super) fn bin(&self) -> &Path {
        self.directory.path()
    }

    pub(super) fn finish(&self) -> Outcome {
        let root = self.directory.path();
        if let Some(seed) = &self.seed
            && self.reused()
        {
            return Outcome::Reused(seed.clone());
        }
        if root.join("recorded").is_file()
            && let Some(output) = Output::read(&root.join("capture"))
        {
            return Outcome::Completed(Rc::new(output));
        }
        Outcome::Unavailable
    }

    pub(super) fn reused(&self) -> bool {
        let path = self.directory.path();
        path.join("reused").is_file()
            || matches!(self.lookup, Some(Lookup::Finished { absent: true }))
                && path.join("reused-with-lookup").is_file()
    }
}

impl Output {
    /// Reject a speculative pass when a known local input already differs.
    /// An unseen file is inconclusive: Tectonic can resolve input elsewhere.
    /// Only the launcher can admit reuse using the generated control file and
    /// the files Tectonic actually handed to Biber.
    pub(super) fn has_changed_source(&self, source_dir: &Path) -> bool {
        let mut remaining = MAX_PROBE_BYTES;
        let mut scratch = [0; MAX_PROBE_PER_FILE];
        self.data.iter().any(|(name, previous)| {
            let path = source_dir.join(name);
            let Ok(metadata) = path.metadata() else {
                return false;
            };
            if !metadata.is_file() {
                return false;
            }
            if metadata.len() != previous.len() as u64 {
                return true;
            }
            let size = previous.len().min(scratch.len()).min(remaining);
            if size == 0 {
                return false;
            }
            remaining -= size;
            let current = &mut scratch[..size];
            File::open(path)
                .and_then(|mut file| file.read_exact(current))
                .is_ok()
                && current != &previous[..size]
        })
    }

    fn read(path: &Path) -> Option<Self> {
        let mut remaining = MAX_BYTES;
        let control = read_bounded(&path.join("control"), &mut remaining)?;
        let names = local_data_sources(&control)?;
        let data = names
            .into_iter()
            .map(|name| {
                let contents = read_bounded(&path.join("data").join(&name), &mut remaining)?;
                Some((name, contents))
            })
            .collect::<Option<_>>()?;
        let bibliography = read_bounded(&path.join("output.bbl"), &mut remaining)?;
        let log = read_bounded(&path.join("output.blg"), &mut remaining)?;
        let text = std::str::from_utf8(&log).ok()?;
        if bibliography.is_empty() || !text.contains("Output to ") || text.contains("ERROR - ") {
            return None;
        }
        Some(Self {
            control,
            data,
            bibliography,
            log,
        })
    }

    fn stage(&self, path: &Path) -> io::Result<()> {
        let data = path.join("data");
        fs::create_dir_all(&data)?;
        fs::write(path.join("control"), &self.control)?;
        fs::write(path.join("output.bbl"), &self.bibliography)?;
        fs::write(path.join("output.blg"), &self.log)?;
        for (name, contents) in &self.data {
            fs::write(data.join(name), contents)?;
        }
        Ok(())
    }
}

fn literal_name(name: &str) -> bool {
    name.as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn local_data_sources(control: &[u8]) -> Option<BTreeSet<String>> {
    let mut reader = Reader::from_reader(control);
    let mut names = BTreeSet::new();
    loop {
        match reader.read_event().ok()? {
            Event::Start(element)
                if element.local_name().as_ref() == "options"
                    && element
                        .try_get_attribute("component")
                        .ok()?
                        .is_some_and(|attribute| attribute.value.as_ref() == "biber") =>
            {
                standard_biber_options(&mut reader, element.name())?;
            }
            Event::Start(element) if element.local_name().as_ref() == "datasource" => {
                let (mut file, mut bibtex, mut literal) = (false, false, false);
                for attribute in element.attributes() {
                    let attribute = attribute.ok()?;
                    match (attribute.key.as_ref(), attribute.value.as_ref()) {
                        ("type", "file") => file = true,
                        ("datatype", "bibtex") => bibtex = true,
                        ("glob", "false") => literal = true,
                        ("encoding", _) => {}
                        _ => return None,
                    }
                }
                let content = reader.read_text(element.name()).ok()?;
                let name = content.as_ref();
                if !(literal && file && bibtex && literal_name(name) && name.ends_with(".bib")) {
                    return None;
                }
                names.insert(name.to_owned());
            }
            Event::Empty(element) if element.local_name().as_ref() == "datasource" => return None,
            Event::DocType(_) => return None,
            Event::Eof => return (!names.is_empty()).then_some(names),
            _ => {}
        }
    }
}

// Biber accepts arbitrary option keys from the control XML. Limit reuse to
// options whose values cannot point the backend at additional input files.
fn standard_biber_options(reader: &mut Reader<&[u8]>, end: QName<'_>) -> Option<()> {
    loop {
        match reader.read_event().ok()? {
            Event::Start(key) if key.local_name().as_ref() == "key" => {
                if !matches!(
                    reader.read_text(key.name()).ok()?.as_ref(),
                    "output_encoding"
                        | "input_encoding"
                        | "debug"
                        | "mincrossrefs"
                        | "minxrefs"
                        | "sortcase"
                        | "sortupper"
                ) {
                    return None;
                }
            }
            Event::End(element) if element.name() == end => return Some(()),
            Event::Eof | Event::DocType(_) => return None,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: &str = r#"<bcf:datasource type="file" datatype="bibtex" glob="false">library.bib</bcf:datasource>"#;

    #[test]
    fn known_local_bibliography_edits_reject_speculation_without_certifying_reuse() {
        let root = tempfile::tempdir().unwrap();
        let library = root.path().join("library.bib");
        let output = Output {
            control: LOCAL.as_bytes().to_vec(),
            data: BTreeMap::from([("library.bib".to_owned(), b"a title\n".to_vec())]),
            bibliography: Vec::new(),
            log: Vec::new(),
        };
        assert!(!output.has_changed_source(root.path()));
        fs::write(&library, "a title\n").unwrap();
        fs::write(root.path().join("unrelated.bib"), "ignored").unwrap();
        assert!(!output.has_changed_source(root.path()));
        for change in ["a Title\n", "a different title\n"] {
            fs::write(&library, change).unwrap();
            assert!(output.has_changed_source(root.path()));
        }
        fs::remove_file(&library).unwrap();
        fs::create_dir(&library).unwrap();
        assert!(!output.has_changed_source(root.path()));
    }

    #[test]
    fn bibliography_admission_probe_has_a_per_file_and_aggregate_byte_budget() {
        let root = tempfile::tempdir().unwrap();
        let previous = vec![b'a'; MAX_PROBE_PER_FILE + 1];
        let mut output = Output {
            control: Vec::new(),
            data: BTreeMap::new(),
            bibliography: Vec::new(),
            log: Vec::new(),
        };
        for index in 0..MAX_PROBE_BYTES / MAX_PROBE_PER_FILE {
            let name = format!("{index}.bib");
            let mut changed_tail = previous.clone();
            changed_tail[MAX_PROBE_PER_FILE] = b'b';
            fs::write(root.path().join(&name), changed_tail).unwrap();
            output.data.insert(name, previous.clone());
        }
        let last = root.path().join("z.bib");
        let mut changed_prefix = previous.clone();
        changed_prefix[0] = b'b';
        fs::write(&last, &changed_prefix).unwrap();
        output.data.insert("z.bib".to_owned(), previous.clone());
        // The replay launcher will still see all the bytes in these files.
        assert!(!output.has_changed_source(root.path()));
        changed_prefix.push(b'c');
        fs::write(last, changed_prefix).unwrap();
        assert!(output.has_changed_source(root.path()));
    }

    #[test]
    fn bibliography_replay_requires_literal_local_bibtex_data() {
        assert_eq!(
            local_data_sources(LOCAL.as_bytes()),
            Some(BTreeSet::from(["library.bib".into()]))
        );
        for unknown in [
            LOCAL.replace("library.bib", "https://example.org/library.bib"),
            LOCAL.replace("library.bib", "data/library.bib"),
            LOCAL
                .replace("library.bib", "*.bib")
                .replace("false", "true"),
            LOCAL.replace("bibtex", "biblatexml"),
            format!(
                r#"<bcf:options component="biber"><bcf:option><bcf:key>input_directory</bcf:key></bcf:option></bcf:options>{LOCAL}"#
            ),
        ] {
            assert!(
                local_data_sources(unknown.as_bytes()).is_none(),
                "{unknown}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn biber_job_checks_the_control_data_and_configuration_at_invocation() {
        use std::{os::unix::fs::PermissionsExt, process::Command};

        let root = tempfile::tempdir().unwrap();
        let biber = root.path().join("biber");
        fs::write(
            &biber,
            "#!/bin/sh\n[ \"$(command -v biber)\" = \"$0\" ] || exit 8\ncat \"$1.bcf\" library.bib > \"$1.bbl\"\nprintf 'Output to %s.bbl\\n' \"$1\" > \"$1.blg\"\n",
        )
        .unwrap();
        let kpsewhich = root.path().join("kpsewhich");
        fs::write(&kpsewhich, "#!/bin/sh\nexit 1\n").unwrap();
        for program in [&biber, &kpsewhich] {
            fs::set_permissions(program, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let mut memo = None;
        for (index, (cite, data, config, reuse_only, reused)) in [
            ("one", "Data", false, false, false),
            ("one", "Data", false, true, true),
            ("two", "Data", false, true, false),
            ("two", "Data", false, false, false),
            ("two", "Edit", false, true, false),
            ("two", "Edit", false, false, false),
            ("two", "Edit", false, true, true),
            ("two", "Edit", true, true, false),
            ("two", "Edit", true, false, false),
        ]
        .into_iter()
        .enumerate()
        {
            let job_dir = root.path().join(format!("job-{index}"));
            fs::create_dir(&job_dir).unwrap();
            let control = format!(
                "<bcf:controlfile>{LOCAL}<bcf:citekey>{cite}</bcf:citekey></bcf:controlfile>"
            );
            fs::write(job_dir.join("main.bcf"), &control).unwrap();
            fs::write(job_dir.join("library.bib"), data).unwrap();
            if config {
                fs::write(job_dir.join("biber.conf"), "<config/>").unwrap();
            }
            let job = Job::prepare(
                &root.path().join("output"),
                Path::new("main.tex"),
                &biber,
                memo.as_ref(),
                reuse_only,
            )
            .unwrap()
            .unwrap();
            let where_to_search =
                std::env::join_paths([job.bin(), root.path(), Path::new("/bin")]).unwrap();
            let result = Command::new(job.bin().join("biber"))
                .arg("main")
                .current_dir(&job_dir)
                .env_clear()
                .env("PATH", &where_to_search)
                .output()
                .unwrap();
            if reuse_only && !reused {
                assert!(!result.status.success());
                assert!(!job_dir.join("main.bbl").exists());
                continue;
            }
            assert!(result.status.success(), "{result:?}");
            assert_eq!(
                fs::read_to_string(job_dir.join("main.bbl")).unwrap(),
                format!("{control}{data}")
            );
            memo = match job.finish() {
                Outcome::Reused(output) if reused => Some(output),
                Outcome::Completed(output) if !reused && !config => Some(output),
                Outcome::Unavailable if config => None,
                _ => panic!("unexpected outcome for Biber invocation {index}"),
            };
        }
    }

    #[cfg(unix)]
    #[test]
    fn parallel_biber_lookup_must_validate_before_replay_is_accepted() {
        use std::{os::unix::fs::PermissionsExt, time::Duration};

        let root = tempfile::tempdir().unwrap();
        let kpsewhich = root.path().join("kpsewhich");
        fs::write(
            &kpsewhich,
            "#!/bin/sh\nif [ -f \"$LOOKUP_TEST_CONFIG\" ]; then\n    printf '%s\\n' \"$LOOKUP_TEST_CONFIG\"\n    exit 0\nfi\nexit 1\n",
        )
        .unwrap();
        fs::set_permissions(&kpsewhich, fs::Permissions::from_mode(0o700)).unwrap();
        let control = format!("<bcf:controlfile>{LOCAL}</bcf:controlfile>");
        let seed = Rc::new(Output {
            control: control.as_bytes().to_vec(),
            data: BTreeMap::from([("library.bib".into(), b"fixture".into())]),
            bibliography: b"bibliography".into(),
            log: b"Output to main.bbl\n".into(),
        });
        let config = root.path().join("global.conf");
        let bin = root.path().join("reusable launcher");
        install_replay_launcher(&bin).unwrap();

        for (global_config, local_input) in [(false, false), (true, false), (false, true)] {
            if global_config {
                fs::write(&config, "<config/>").unwrap();
            }
            let input = tempfile::tempdir().unwrap();
            fs::write(input.path().join("main.bcf"), &control).unwrap();
            fs::write(input.path().join("library.bib"), "fixture").unwrap();
            if local_input {
                fs::write(input.path().join("texmf.cnf"), "local override").unwrap();
            }
            let mut job = Job::prepare(
                &root.path().join("output"),
                Path::new("main.tex"),
                Path::new("/bin/false"),
                Some(&seed),
                true,
            )
            .unwrap()
            .unwrap();
            let mut invocation = Command::new(bin.join("biber"));
            invocation
                .arg("main")
                .current_dir(input.path())
                .env(
                    "PATH",
                    std::env::join_paths([job.bin(), root.path()]).unwrap(),
                )
                .env("LOOKUP_TEST_CONFIG", &config);
            job.lookup = Some(job.lookup_in_sibling(&invocation).unwrap());
            job.use_replay_launcher(&mut invocation, &bin).unwrap();
            assert!(invocation.status().unwrap().success());
            if local_input {
                assert!(
                    job.reused(),
                    "unexpected input should run the actual lookup"
                );
            } else {
                assert!(!job.reused(), "a speculative replay is still unverified");
            }
            let deadline = std::time::Instant::now() + Duration::from_secs(3);
            while job.lookup_pending() {
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(job.reused(), !global_config);
            if global_config {
                fs::remove_file(&config).unwrap();
            }
        }
    }
}
