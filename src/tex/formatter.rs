//! tex-fmt only handles explicit stdin/stdout formatting, never user-file writes.
use super::{Event, Request, Snapshot};
use crate::{private_workspace::PrivateWorkspace, process::OwnedChild};
use std::{
    fs::{self, File},
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use tiptoptyp_core::text::{LspRange, LspTextEdit, ScalarOffset, lsp_position_at_scalar};
const MAX_OUTPUT: u64 = 32 * 1024 * 1024;
pub(super) struct Job {
    invocation: Invocation,
    source: std::sync::Arc<str>,
    request: Request,
    started: Instant,
}
struct Invocation {
    child: OwnedChild,
    _directory: tempfile::TempDir,
    output: std::path::PathBuf,
    error: std::path::PathBuf,
}

impl Job {
    pub(super) fn start(snapshot: &Snapshot, request: Request) -> Result<Self, String> {
        let path = url::Url::parse(&snapshot.uri)
            .ok()
            .and_then(|u| u.to_file_path().ok());
        let cwd = path
            .as_deref()
            .and_then(|p| p.parent())
            .filter(|p| p.is_dir())
            .unwrap_or(&snapshot.root);
        Ok(Self {
            invocation: start(
                &snapshot.source,
                &snapshot.root,
                cwd,
                &snapshot.tools.tex_fmt,
            )?,
            source: snapshot.source.clone(),
            request,
            started: Instant::now(),
        })
    }
    pub(super) fn poll(&mut self) -> Option<Event> {
        let invocation = &mut self.invocation;
        let result = match invocation.child.try_wait() {
            Ok(None)
                if self.started.elapsed() < Duration::from_secs(30)
                    && output_bounded(&invocation.output, &invocation.error) =>
            {
                return None;
            }
            Ok(None) => Err("tex-fmt exceeded its time or output limit".to_owned()),
            Err(error) => Err(error.to_string()),
            Ok(Some(status)) if status.success() => read(&invocation.output).and_then(|text| {
                if text.trim().is_empty() && !self.source.trim().is_empty() {
                    Err("tex-fmt returned empty output for nonempty source".to_owned())
                } else {
                    Ok(minimal_edits(&self.source, &text))
                }
            }),
            Ok(Some(status)) => Err(format!(
                "tex-fmt exited with {status}: {}",
                read(&invocation.error).unwrap_or_default()
            )),
        };
        Some(match result {
            Ok(edits) => Event::Formatted {
                request: self.request.clone(),
                edits,
            },
            Err(message) => Event::RequestFailed {
                request: self.request.clone(),
                message,
            },
        })
    }
}

fn start(
    source: &str,
    root: &std::path::Path,
    cwd: &std::path::Path,
    tool: &crate::toolchain::ToolResolution,
) -> Result<Invocation, String> {
    tool.command
        .validate_for_tool(crate::toolchain::ToolKind::TexFmt)
        .map_err(|error| format!("Could not start tex-fmt: {error}"))?;
    let run = || -> std::io::Result<Invocation> {
        let directory = PrivateWorkspace::open(root)?.temp_dir("tex-format-")?;
        let input = directory.path().join("stdin.tex");
        fs::write(&input, source.as_bytes())?;
        let output = directory.path().join("stdout.tex");
        let error = directory.path().join("stderr.log");
        let mut command = Command::new(&tool.program);
        command.current_dir(cwd);
        tool.command.apply(&mut command)?;
        command
            .stdin(File::open(input)?)
            .stdout(File::create(&output)?)
            .stderr(Stdio::from(File::create(&error)?));
        let child = OwnedChild::spawn(&mut command)?;
        Ok(Invocation {
            child,
            _directory: directory,
            output,
            error,
        })
    };
    run().map_err(|e| format!("Could not start tex-fmt: {e}"))
}

fn output_bounded(output: &std::path::Path, error: &std::path::Path) -> bool {
    [output, error]
        .into_iter()
        .all(|p| fs::metadata(p).is_ok_and(|m| m.len() <= MAX_OUTPUT))
}

pub(crate) fn format_example(
    source: &str,
    root: &std::path::Path,
    tool: &crate::toolchain::ToolResolution,
) -> Result<String, String> {
    if source.len() > 256 * 1024 {
        return Err("TeX code block exceeds the 256 KiB formatting limit.".into());
    }
    let Invocation {
        child,
        _directory,
        output,
        error,
    } = start(source, root, root, tool)?;
    let status = child
        .wait(Duration::from_secs(20), || {
            if output_bounded(&output, &error) {
                Ok(())
            } else {
                Err(std::io::Error::other("tex-fmt exceeded the output limit"))
            }
        })
        .map_err(|error| error.to_string())?;
    if status.success() {
        read(&output)
    } else {
        Err(format!(
            "tex-fmt exited with {status}: {}",
            read(&error).unwrap_or_default()
        ))
    }
}
fn read(path: &std::path::Path) -> Result<String, String> {
    let mut text = String::new();
    File::open(path)
        .and_then(|f| f.take(MAX_OUTPUT + 1).read_to_string(&mut text))
        .map_err(|e| e.to_string())?;
    if text.len() as u64 > MAX_OUTPUT {
        return Err("tex-fmt output is too large".into());
    }
    Ok(text)
}

/// Retain only the changed span of a whole-buffer CLI formatter reply.
pub(crate) fn minimal_edits(source: &str, formatted: &str) -> Vec<LspTextEdit> {
    if source == formatted {
        return Vec::new();
    }
    let mut prefix: usize = source
        .chars()
        .zip(formatted.chars())
        .take_while(|(a, b)| a == b)
        .map(|(ch, _)| ch.len_utf8())
        .sum();
    let mut suffix: usize = source[prefix..]
        .chars()
        .rev()
        .zip(formatted[prefix..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(ch, _)| ch.len_utf8())
        .sum();
    // LSP cannot address the space between CR and LF. Include that shared
    // byte in the replacement when the compact edit would split a terminator.
    let splits_crlf = |at: usize| {
        at.checked_sub(1)
            .is_some_and(|previous| source.as_bytes().get(previous..=at) == Some(b"\r\n"))
    };
    prefix -= usize::from(splits_crlf(prefix));
    suffix -= usize::from(splits_crlf(source.len() - suffix));
    let position =
        |byte| lsp_position_at_scalar(source, ScalarOffset::new(source[..byte].chars().count()));
    vec![LspTextEdit {
        range: LspRange {
            start: position(prefix),
            end: position(source.len() - suffix),
        },
        new_text: formatted[prefix..formatted.len() - suffix].to_owned(),
    }]
}
#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn fake_formatter(root: &std::path::Path, source: &str) -> (Snapshot, Request) {
        use std::os::unix::fs::PermissionsExt;
        let program = root.join("formatter-stub");
        fs::write(&program, "#!/bin/sh\n/bin/cat >/dev/null\n").unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let mut snapshot = crate::tex::tests::snapshot(root, source);
        snapshot.tools.tex_fmt.program = program;
        snapshot.tools.tex_fmt.origin = crate::toolchain::ToolOrigin::Custom;
        let request = Request {
            identity: snapshot.identity(),
            kind: crate::tex::RequestKind::Format { token: 17 },
        };
        (snapshot, request)
    }

    #[cfg(unix)]
    #[test]
    fn reporting_arguments_are_rejected_at_formatter_start_even_without_settings_validation() {
        let root = tempfile::tempdir().unwrap();
        let (mut snapshot, request) = fake_formatter(root.path(), "Original document.\n");
        for report in [
            "--help",
            "--args",
            "--completion bash",
            "--man",
            "-ch",
            "-V",
        ] {
            snapshot.tools.tex_fmt.command.arguments = format!("--stdin --quiet {report}");
            let result = Job::start(&snapshot, request.clone());
            let rejected = result.is_err();
            drop(result);
            assert!(
                rejected,
                "{report}: cannot start a formatter that emits a report instead of source"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn empty_successful_formatter_output_cannot_erase_nonempty_source() {
        let root = tempfile::tempdir().unwrap();
        for source in ["Original document.\n", " \n\t"] {
            let (snapshot, request) = fake_formatter(root.path(), source);
            let mut job = Job::start(&snapshot, request).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            let event = loop {
                if let Some(event) = job.poll() {
                    break event;
                }
                assert!(Instant::now() < deadline, "fake formatter did not finish");
                std::thread::sleep(Duration::from_millis(1));
            };
            match event {
                Event::RequestFailed { message, .. } if !source.trim().is_empty() => {
                    assert!(message.contains("empty"), "{message}");
                }
                Event::Formatted { edits, .. } if source.trim().is_empty() => {
                    let result = tiptoptyp_core::text::apply_text_edits(
                        source,
                        &edits,
                        [ScalarOffset::new(0); 2],
                    )
                    .unwrap();
                    assert_eq!(result.text, "");
                }
                _ => panic!(
                    "empty output must be rejected for authored text and allowed for whitespace-only input"
                ),
            }
        }
    }
    #[test]
    fn full_output_preserves_unicode_and_cursors_outside_the_changed_span() {
        use tiptoptyp_core::text::apply_text_edits;
        for (source, output) in [
            ("é😀 left   right\nlast", "é😀 left right\nlast"),
            ("α😀\r\nlast\r\n", "α😀\nlast\n"),
            ("line\r\n", "line\r"),
            ("", "é😀"),
            ("abc", ""),
            ("same", "same"),
        ] {
            let edits = minimal_edits(source, output);
            let result = apply_text_edits(
                source,
                &edits,
                [
                    ScalarOffset::new(0),
                    ScalarOffset::new(source.chars().count()),
                ],
            )
            .unwrap();
            assert_eq!(result.text, output);
            assert_eq!(result.mapped_offsets[1].get(), output.chars().count());
        }
    }
}
