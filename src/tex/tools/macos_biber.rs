use std::{
    fs,
    io::{self, Read},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

pub(super) fn universal(program: &Path) -> bool {
    let mut magic = [0; 4];
    program.is_absolute()
        && program.file_name().is_some_and(|name| name == "biber")
        && crate::toolchain::is_executable(program)
        && fs::File::open(program)
            .and_then(|mut file| file.read_exact(&mut magic))
            .is_ok()
        && matches!(u32::from_be_bytes(magic), 0xcafebabe | 0xcafebabf)
}

pub(super) fn launcher(program: &Path, bin: &Path, lipo: &Path) -> io::Result<PathBuf> {
    fs::create_dir(bin)?;
    let launcher = bin.join("biber");
    let mut script = String::from("#!/bin/sh\n");
    for (key, path) in [("program", program), ("bin", bin), ("lipo", lipo)] {
        let value = path
            .to_str()
            .ok_or_else(|| io::Error::other("Invalid Biber path"))?;
        script.push_str(&format!(
            "{key}={}\n",
            shlex::try_quote(value).map_err(io::Error::other)?
        ));
    }
    script.push_str(include_str!("macos-biber.sh"));
    fs::write(&launcher, script)?;
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700))?;
    Ok(launcher)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn executable(path: &Path, data: &[u8]) {
        fs::write(path, data).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn scripts_and_thin_binaries_bypass_the_macos_bootstrap() {
        let root = tempfile::tempdir().unwrap();
        let biber = root.path().join("biber");
        for (header, expected) in [
            (*b"#!/b", false),
            (0xfeedfacfu32.to_be_bytes(), false),
            (0xcafebabeu32.to_be_bytes(), true),
            (0xcafebabfu32.to_be_bytes(), true),
        ] {
            executable(&biber, &header);
            assert_eq!(universal(&biber), expected);
        }
    }

    #[test]
    fn only_a_failed_architecture_extraction_retries_the_same_invocation_once() {
        let root = tempfile::Builder::new()
            .prefix("TeX's tools ")
            .tempdir()
            .unwrap();
        let program = root.path().join("biber");
        let lipo = root.path().join("lipo");
        executable(
            &program,
            br#"#!/bin/sh
printf '%s\n' "$REASON" >&2
exit "$STATUS"
"#,
        );
        executable(
            &lipo,
            br#"#!/bin/sh
set -eu
test "$1" = "$ORIGINAL"
test "$2" = -thin
test "$3" = "$(/usr/bin/uname -m)"
test "$4" = -output
echo attempt >> "$ORIGINAL.calls"
cp "$ORIGINAL.native" "$5"
"#,
        );
        executable(
            &program.with_extension("native"),
            br#"#!/bin/sh
printf '%s\n' "$@"
exit 7
"#,
        );
        let command = launcher(&program, &root.path().join("bootstrap"), &lipo).unwrap();
        let invoke = |reason: &str, status: i32| {
            Command::new(&command)
                .env("ORIGINAL", &program)
                .env("REASON", reason)
                .env("STATUS", status.to_string())
                .args(["--sortlocale", "en GB", "a 'quoted' $(exit 9)"])
                .output()
                .unwrap()
        };
        let failure =
            "/Library/TeX/texbin/biber: extracting arm64 binary with lipo failed (wstatus=256)";
        for (reason, status) in [("notice", 0), ("unrelated", 255), (failure, 2)] {
            let output = invoke(reason, status);
            assert_eq!(output.status.code(), Some(status));
            assert_eq!(output.stderr, format!("{reason}\n").as_bytes());
        }
        assert!(!program.with_extension("calls").exists());
        for attempt in 1..=2 {
            let output = invoke(failure, 255);
            assert_eq!(output.status.code(), Some(7), "{output:?}");
            assert!(output.stderr.is_empty());
            assert_eq!(
                output.stdout,
                b"--sortlocale\nen GB\na 'quoted' $(exit 9)\n"
            );
            assert_eq!(
                fs::read_to_string(program.with_extension("calls")).unwrap(),
                "attempt\n".repeat(attempt)
            );
        }
    }
}
