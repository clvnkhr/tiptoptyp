//! Replay successful Biber output only at the boundary where Tectonic supplies
//! the exact control file and data to its external tool.
use super::auxiliary::read_bounded;
use quick_xml::{Reader, events::Event, name::QName};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::Path,
    rc::Rc,
};

const MAX_BYTES: u64 = 4 * 1024 * 1024;

pub(super) struct Output {
    control: Vec<u8>,
    data: BTreeMap<String, Vec<u8>>,
    bibliography: Vec<u8>,
    log: Vec<u8>,
}

pub(super) struct Job {
    directory: tempfile::TempDir,
    seed: Option<Rc<Output>>,
}

pub(super) enum Outcome {
    Reused(Rc<Output>),
    Completed(Rc<Output>),
    Unavailable,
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
        let Some(program) = program.to_str() else {
            return Ok(None);
        };
        let directory = tempfile::Builder::new()
            .prefix("biber-job-")
            .tempdir_in(output.parent().unwrap())?;
        let Some(state) = directory.path().to_str() else {
            return Ok(None);
        };
        let quote = |value: &str| shlex::try_quote(value).map(|value| value.into_owned());
        let (Ok(program), Ok(state), Ok(stem)) = (quote(program), quote(state), quote(stem)) else {
            return Ok(None);
        };
        let script = format!(
            "#!/bin/sh\nprogram={program}\nstate={state}\njob={stem}\nreuse_only={reuse_only}\n{}",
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
        }))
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
        self.directory.path().join("reused").is_file()
    }
}

impl Output {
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
}
