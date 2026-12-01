//! Resolves the compiler and language-server sidecars.
//!
//! Packaged builds prefer the pinned binaries shipped beside tiptoptyp. A user
//! may select an explicit executable instead. Development-only environment and
//! `PATH` discovery remain recovery routes, but are surfaced as fallbacks.

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

use crate::settings::{ToolMode, ToolPreference};

// Build-time values from the packaging manifest, not process environment reads.
pub(crate) const BUNDLED_TYPST_VERSION: &str = env!("TIPTOPTYP_BUNDLED_TYPST_VERSION");
pub(crate) const BUNDLED_TINYMIST_VERSION: &str = env!("TIPTOPTYP_BUNDLED_TINYMIST_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolKind {
    Typst,
    Tinymist,
    Tectonic,
    Texlab,
    Badness,
    TexFmt,
}

impl ToolKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Typst => "Typst",
            Self::Tinymist => "Tinymist",
            Self::Tectonic => "Tectonic",
            Self::Texlab => "TexLab",
            Self::Badness => "Badness",
            Self::TexFmt => "tex-fmt",
        }
    }

    /// Stable process options shown verbatim in Settings. Paths and operation
    /// toggles are added separately at launch.
    pub(crate) fn default_arguments(self) -> &'static str {
        match self {
            Self::Typst => "watch --diagnostic-format short",
            Self::Tinymist | Self::Badness => "lsp",
            Self::Tectonic => {
                "-X --chatter minimal --color never compile --untrusted --keep-logs --keep-intermediates"
            }
            Self::Texlab => "",
            Self::TexFmt => "--stdin --quiet",
        }
    }

    pub(crate) fn binary_name(self) -> &'static str {
        match self {
            Self::Typst => "typst",
            Self::Tinymist => "tinymist",
            Self::Tectonic => "tectonic",
            Self::Texlab => "texlab",
            Self::Badness => "badness",
            Self::TexFmt => "tex-fmt",
        }
    }

    pub(crate) fn bundled_version(self) -> &'static str {
        match self {
            Self::Typst => BUNDLED_TYPST_VERSION,
            Self::Tinymist => BUNDLED_TINYMIST_VERSION,
            Self::Tectonic => env!("TIPTOPTYP_BUNDLED_TECTONIC_VERSION"),
            Self::Texlab => env!("TIPTOPTYP_BUNDLED_TEXLAB_VERSION"),
            Self::Badness => env!("TIPTOPTYP_BUNDLED_BADNESS_VERSION"),
            Self::TexFmt => env!("TIPTOPTYP_BUNDLED_TEX_FMT_VERSION"),
        }
    }

    fn environment_variable(self) -> &'static str {
        match self {
            Self::Typst => "TIPTOPTYP_TYPST",
            Self::Tinymist => "TIPTOPTYP_TINYMIST",
            Self::Tectonic => "TIPTOPTYP_TECTONIC",
            Self::Texlab => "TIPTOPTYP_TEXLAB",
            Self::Badness => "TIPTOPTYP_BADNESS",
            Self::TexFmt => "TIPTOPTYP_TEX_FMT",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EnvironmentOverride {
    variable: &'static str,
    program: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolOrigin {
    Bundled,
    Custom,
    Environment,
    Path,
    Missing,
}

impl ToolOrigin {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Bundled => "Bundled",
            Self::Custom => "Custom path",
            Self::Environment => "Environment override",
            Self::Path => "PATH fallback",
            Self::Missing => "Unavailable",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToolResolution {
    pub(crate) bundled_program: Option<PathBuf>,
    pub(crate) command: crate::tool_command::CommandCustomization,
    pub(crate) kind: ToolKind,
    pub(crate) program: PathBuf,
    pub(crate) origin: ToolOrigin,
    pub(crate) fallback_reason: Option<String>,
}

impl ToolResolution {
    fn new(
        kind: ToolKind,
        program: PathBuf,
        origin: ToolOrigin,
        fallback_reason: Option<String>,
    ) -> Self {
        Self {
            bundled_program: None,
            command: crate::tool_command::CommandCustomization::for_tool(kind),
            kind,
            program,
            origin,
            fallback_reason,
        }
    }

    pub(crate) fn is_available(&self) -> bool {
        self.origin != ToolOrigin::Missing
    }

    pub(crate) fn detail(&self) -> String {
        if self.origin == ToolOrigin::Bundled {
            format!(
                "{} {} · {}",
                self.origin.label(),
                self.kind.bundled_version(),
                self.program.display()
            )
        } else {
            format!("{} · {}", self.origin.label(), self.program.display())
        }
    }
}

pub(crate) fn resolve_tool(kind: ToolKind, preference: &ToolPreference) -> ToolResolution {
    let bundled = bundled_candidates(kind);
    let mut resolution = resolve_from(
        kind,
        preference,
        &bundled,
        || tool_environment_override(kind, |name| env::var_os(name)),
        || find_on_path(kind.binary_name()),
    );
    resolution.bundled_program = bundled
        .iter()
        .find_map(|path| absolute_bundled_program(path));
    resolution.command = preference.command.clone();
    resolution
}

/// Explicit package verification only; never called by Settings or startup.
/// This exercises exactly the same lazy expansion used by real tool workers.
pub(crate) fn validate_bundled() -> Result<(), String> {
    for kind in [
        ToolKind::Typst,
        ToolKind::Tinymist,
        ToolKind::Tectonic,
        ToolKind::Texlab,
        ToolKind::Badness,
        ToolKind::TexFmt,
    ] {
        let resolution = resolve_tool(kind, &ToolPreference::for_tool(kind));
        if resolution.origin != ToolOrigin::Bundled {
            return Err(format!(
                "{} is not bundled: {}",
                kind.label(),
                resolution.detail()
            ));
        }
        let program = crate::bundled_payload::prepare_program(resolution.program.as_os_str())
            .map_err(|error| format!("Could not prepare bundled {}: {error}", kind.label()))?;
        let output = std::process::Command::new(&program)
            .arg("--version")
            .output()
            .map_err(|error| format!("Could not run bundled {}: {error}", kind.label()))?;
        let reported = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        if !output.status.success() || !reported.contains(kind.bundled_version()) {
            return Err(format!(
                "Bundled {} reported {:?} ({}); expected {}",
                kind.label(),
                reported.trim(),
                output.status,
                kind.bundled_version()
            ));
        }
    }
    #[cfg(target_os = "macos")]
    crate::ltex::validate_bundled()?;
    Ok(())
}

fn tool_environment_override<Lookup>(
    kind: ToolKind,
    mut lookup: Lookup,
) -> Option<EnvironmentOverride>
where
    Lookup: FnMut(&str) -> Option<OsString>,
{
    let variable = kind.environment_variable();
    lookup(variable).map(|program| EnvironmentOverride {
        variable,
        program: PathBuf::from(program),
    })
}

fn resolve_from<Environment, SearchPath>(
    kind: ToolKind,
    preference: &ToolPreference,
    bundled: &[PathBuf],
    environment: Environment,
    search_path: SearchPath,
) -> ToolResolution
where
    Environment: FnOnce() -> Option<EnvironmentOverride>,
    SearchPath: FnOnce() -> Option<PathBuf>,
{
    let mut problems = Vec::new();

    if preference.mode == ToolMode::Custom {
        let custom = preference.custom_path.trim();
        if custom.is_empty() {
            problems.push(format!("No custom {} path is selected", kind.label()));
        } else {
            let custom = PathBuf::from(custom);
            if let Some(program) = absolute_executable(&custom) {
                return ToolResolution::new(kind, program, ToolOrigin::Custom, None);
            }
            problems.push(format!(
                "Custom {} path is not an executable file: {}",
                kind.label(),
                custom.display()
            ));
        }
    }

    if let Some(program) = bundled
        .iter()
        .find_map(|candidate| absolute_bundled_program(candidate))
    {
        return ToolResolution::new(
            kind,
            program,
            ToolOrigin::Bundled,
            (!problems.is_empty()).then(|| {
                format!(
                    "{}; using bundled {} {}",
                    problems.join("; "),
                    kind.label(),
                    kind.bundled_version()
                )
            }),
        );
    }

    if preference.mode == ToolMode::Bundled {
        problems.push(format!(
            "Bundled {} {} is not present",
            kind.label(),
            kind.bundled_version()
        ));
    } else {
        problems.push(format!(
            "Bundled {} {} is also not present",
            kind.label(),
            kind.bundled_version()
        ));
    }

    if let Some(environment) = environment() {
        if let Some(program) = absolute_executable(&environment.program) {
            return ToolResolution::new(
                kind,
                program,
                ToolOrigin::Environment,
                Some(format!(
                    "{}; using the {} development override",
                    problems.join("; "),
                    environment.variable,
                )),
            );
        }
        problems.push(format!(
            "{} does not point to an executable file",
            environment.variable
        ));
    }

    if let Some(program) = search_path() {
        return ToolResolution::new(
            kind,
            program,
            ToolOrigin::Path,
            Some(format!(
                "{}; using the executable found on PATH",
                problems.join("; ")
            )),
        );
    }

    ToolResolution::new(
        kind,
        PathBuf::from(executable_file_name(kind.binary_name())),
        ToolOrigin::Missing,
        Some(format!(
            "{}; no {} executable was found on PATH",
            problems.join("; "),
            kind.label()
        )),
    )
}

fn bundled_candidates(kind: ToolKind) -> Vec<PathBuf> {
    let binary = executable_file_name(kind.binary_name());
    let mut candidates = crate::bundled_payload::packaged_candidates(&binary);
    if !cfg!(feature = "production") {
        // Development staging stays directly executable. Production bundles use
        // only the manifest-backed, architecture-specific compressed layout.
        let sidecar = sidecar_artifact_name(kind.binary_name());
        if let Ok(current_executable) = env::current_exe()
            && let Some(executable_dir) = current_executable.parent()
        {
            candidates.push(executable_dir.join(&binary));
            candidates.push(executable_dir.join(&sidecar));
            candidates.push(
                executable_dir
                    .join("../Resources/toolchain")
                    .join(target_triple())
                    .join(&binary),
            );
            candidates.push(
                executable_dir
                    .join("toolchain")
                    .join(target_triple())
                    .join(&binary),
            );
        }
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        candidates.push(manifest_dir.join("toolchain/bin").join(sidecar));
        candidates.push(
            manifest_dir
                .join("resources/toolchain")
                .join(target_triple())
                .join(binary),
        );
    }
    candidates
}

fn absolute_bundled_program(path: &Path) -> Option<PathBuf> {
    if crate::bundled_payload::is_packaged_payload(path) {
        path.canonicalize().ok()
    } else {
        absolute_executable(path)
    }
}

fn executable_file_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    }
}

fn sidecar_artifact_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}-{}.exe", target_triple())
    } else {
        format!("{name}-{}", target_triple())
    }
}

pub(crate) fn target_triple() -> &'static str {
    #[cfg(all(target_arch = "aarch64", target_os = "macos"))]
    return "aarch64-apple-darwin";
    #[cfg(all(target_arch = "x86_64", target_os = "macos"))]
    return "x86_64-apple-darwin";
    #[cfg(all(target_arch = "aarch64", target_os = "windows", target_env = "msvc"))]
    return "aarch64-pc-windows-msvc";
    #[cfg(all(target_arch = "x86_64", target_os = "windows", target_env = "msvc"))]
    return "x86_64-pc-windows-msvc";
    #[cfg(all(target_arch = "aarch64", target_os = "linux", target_env = "gnu"))]
    return "aarch64-unknown-linux-gnu";
    #[cfg(all(target_arch = "x86_64", target_os = "linux", target_env = "gnu"))]
    return "x86_64-unknown-linux-gnu";
    #[cfg(all(target_arch = "aarch64", target_os = "linux", target_env = "musl"))]
    return "aarch64-unknown-linux-musl";
    #[cfg(all(target_arch = "x86_64", target_os = "linux", target_env = "musl"))]
    return "x86_64-unknown-linux-musl";
    #[allow(unreachable_code)]
    "unsupported-target"
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    for directory in env::split_paths(&path) {
        #[cfg(windows)]
        {
            let extensions = env::var_os("PATHEXT").unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD".into());
            for extension in extensions.to_string_lossy().split(';') {
                let candidate = directory.join(format!("{name}{extension}"));
                if let Some(candidate) = absolute_executable(&candidate) {
                    return Some(candidate);
                }
            }
        }
        #[cfg(not(windows))]
        {
            let candidate = directory.join(name);
            if let Some(candidate) = absolute_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

pub(crate) fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn absolute_executable(path: &Path) -> Option<PathBuf> {
    if is_executable(path) {
        path.canonicalize().ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn executable(directory: &Path, name: &str) -> PathBuf {
        let path = directory.join(name);
        std::fs::write(&path, b"tool").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = std::fs::metadata(&path).unwrap().permissions();
            permissions.set_mode(0o755);
            std::fs::set_permissions(&path, permissions).unwrap();
        }
        path
    }

    #[test]
    fn bundled_is_the_default_without_a_fallback() {
        let directory = tempfile::tempdir().unwrap();
        let bundled = executable(directory.path(), "typst");
        let resolved = resolve_from(
            ToolKind::Typst,
            &ToolPreference::default(),
            std::slice::from_ref(&bundled),
            || None,
            || None,
        );
        assert_eq!(resolved.program, bundled.canonicalize().unwrap());
        assert_eq!(resolved.origin, ToolOrigin::Bundled);
        assert_eq!(resolved.fallback_reason, None);
    }

    #[test]
    fn manifest_backed_tools_resolve_without_extracting_and_custom_paths_still_win() {
        use sha2::{Digest, Sha256};
        let directory = tempfile::tempdir().unwrap();
        let archive = directory.path().join("typst.zst");
        // Availability only reads the manifest and file metadata: intentionally
        // not a valid Zstandard frame, so this cannot accidentally test extraction.
        std::fs::write(&archive, b"compressed payload token").unwrap();
        std::fs::write(
            directory.path().join("manifest.tsv"),
            format!("typst\t3\t{}\n", hex::encode(Sha256::digest(b"abc"))),
        )
        .unwrap();
        let resolved = resolve_from(
            ToolKind::Typst,
            &ToolPreference::default(),
            std::slice::from_ref(&archive),
            || panic!("bundled availability must not inspect environment fallbacks"),
            || panic!("bundled availability must not search PATH"),
        );
        assert_eq!(resolved.origin, ToolOrigin::Bundled);
        assert_eq!(resolved.program, archive.canonicalize().unwrap());
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 2);
        let custom = executable(directory.path(), "custom");
        let preference = ToolPreference {
            mode: ToolMode::Custom,
            custom_path: custom.display().to_string(),
            ..Default::default()
        };
        let resolved = resolve_from(ToolKind::Typst, &preference, &[archive], || None, || None);
        assert_eq!(resolved.origin, ToolOrigin::Custom);
        assert_eq!(resolved.program, custom.canonicalize().unwrap());
    }

    #[test]
    fn valid_custom_path_wins_over_the_bundle() {
        let directory = tempfile::tempdir().unwrap();
        let bundled = executable(directory.path(), "typst-bundled");
        let custom = executable(directory.path(), "typst-custom");
        let preference = ToolPreference {
            command: Default::default(),
            mode: ToolMode::Custom,
            custom_path: custom.display().to_string(),
        };
        let resolved = resolve_from(ToolKind::Typst, &preference, &[bundled], || None, || None);
        assert_eq!(resolved.program, custom.canonicalize().unwrap());
        assert_eq!(resolved.origin, ToolOrigin::Custom);
        assert_eq!(resolved.fallback_reason, None);
    }

    #[test]
    fn broken_custom_path_falls_back_visibly_to_the_bundle() {
        let directory = tempfile::tempdir().unwrap();
        let bundled = executable(directory.path(), "tinymist-bundled");
        let missing = directory.path().join("missing");
        let preference = ToolPreference {
            command: Default::default(),
            mode: ToolMode::Custom,
            custom_path: missing.display().to_string(),
        };
        let resolved = resolve_from(
            ToolKind::Tinymist,
            &preference,
            &[bundled],
            || None,
            || None,
        );
        assert_eq!(resolved.origin, ToolOrigin::Bundled);
        assert!(
            resolved
                .fallback_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("Custom Tinymist path"))
        );
    }

    #[test]
    fn path_recovery_is_never_silent() {
        let directory = tempfile::tempdir().unwrap();
        let path_tool = executable(directory.path(), "typst-path");
        let resolved = resolve_from(
            ToolKind::Typst,
            &ToolPreference::default(),
            &[],
            || None,
            || Some(path_tool.clone()),
        );
        assert_eq!(resolved.program, path_tool);
        assert_eq!(resolved.origin, ToolOrigin::Path);
        assert!(resolved.fallback_reason.is_some());
    }

    #[test]
    fn environment_fallback_reports_the_name_that_selected_the_tool() {
        let directory = tempfile::tempdir().unwrap();
        let environment = executable(directory.path(), "typst-environment");
        let resolved = resolve_from(
            ToolKind::Typst,
            &ToolPreference::default(),
            &[],
            || {
                Some(EnvironmentOverride {
                    variable: "TIPTOPTYP_TYPST",
                    program: environment.clone(),
                })
            },
            || None,
        );

        assert_eq!(resolved.origin, ToolOrigin::Environment);
        assert!(
            resolved
                .fallback_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("TIPTOPTYP_TYPST"))
        );
    }

    #[test]
    fn complete_absence_is_reported() {
        let resolved = resolve_from(
            ToolKind::Tinymist,
            &ToolPreference::default(),
            &[],
            || None,
            || None,
        );
        assert_eq!(resolved.origin, ToolOrigin::Missing);
        assert!(!resolved.is_available());
        assert!(
            resolved
                .fallback_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("no Tinymist executable"))
        );
    }

    #[test]
    fn recovery_discovery_is_lazy_when_the_bundle_is_valid() {
        use std::cell::Cell;

        let directory = tempfile::tempdir().unwrap();
        let bundled = executable(directory.path(), "typst");
        let environment_called = Cell::new(false);
        let path_called = Cell::new(false);
        let resolved = resolve_from(
            ToolKind::Typst,
            &ToolPreference::default(),
            &[bundled],
            || {
                environment_called.set(true);
                None
            },
            || {
                path_called.set(true);
                None
            },
        );

        assert_eq!(resolved.origin, ToolOrigin::Bundled);
        assert!(!environment_called.get());
        assert!(!path_called.get());
    }

    #[test]
    fn recovery_discovery_is_lazy_when_a_custom_tool_is_valid() {
        use std::cell::Cell;

        let directory = tempfile::tempdir().unwrap();
        let custom = executable(directory.path(), "tinymist-custom");
        let preference = ToolPreference {
            command: Default::default(),
            mode: ToolMode::Custom,
            custom_path: custom.display().to_string(),
        };
        let environment_called = Cell::new(false);
        let path_called = Cell::new(false);

        let resolved = resolve_from(
            ToolKind::Tinymist,
            &preference,
            &[],
            || {
                environment_called.set(true);
                None
            },
            || {
                path_called.set(true);
                None
            },
        );

        assert_eq!(resolved.origin, ToolOrigin::Custom);
        assert!(!environment_called.get());
        assert!(!path_called.get());
    }

    #[test]
    fn bundled_version_labels_match_the_packaging_manifest() {
        let manifest = include_str!("../toolchain/manifest.tsv");
        for (tool, expected) in [
            ("typst", BUNDLED_TYPST_VERSION),
            ("tinymist", BUNDLED_TINYMIST_VERSION),
        ] {
            let versions = manifest
                .lines()
                .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
                .filter_map(|line| {
                    let fields = line.split_whitespace().collect::<Vec<_>>();
                    (fields.first() == Some(&tool)).then_some(fields[3])
                })
                .collect::<Vec<_>>();
            assert_eq!(versions.len(), 6, "{tool}");
            assert!(
                versions.iter().all(|version| *version == expected),
                "{tool} runtime label {expected} drifted from {versions:?}"
            );
        }
    }
}
