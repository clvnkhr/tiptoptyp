//! Pinned native renderer; no runtime downloads or system-library fallback.
use super::*;

const VERSION: &str = "7881";
const BINDING_VERSION: &str = "0.9.6";
const TARGETS: &[(&str, &str, &str)] = &[
    (
        "aarch64-apple-darwin",
        "mac-arm64",
        "52e94ca5aa8847934330daf3f8150c190682c5ca93831468794f8b90d4392e40",
    ),
    (
        "x86_64-apple-darwin",
        "mac-x64",
        "6dedf83990e0e3d6b7c93c9e7589c5a126b0ae14b7464d76120cff7a26afb18b",
    ),
    (
        "x86_64-unknown-linux-gnu",
        "linux-x64",
        "1470e21b8b4a3b4ad7f85684e2da11d94f3b69a86d81dee11b9b6709d927ac1d",
    ),
    (
        "aarch64-unknown-linux-gnu",
        "linux-arm64",
        "ee7f7b7d5468958336a818c1cd580bdd20972846b7377b13f9a923d92d1d4674",
    ),
    (
        "x86_64-pc-windows-msvc",
        "win-x64",
        "73cc0de638ac2095e7445bf56a38200a5b7c7ca0e9f4ba144598f2457377ac08",
    ),
    (
        "aarch64-pc-windows-msvc",
        "win-arm64",
        "d3035d4d2cacac6ecd1a2ece197a3d702a1b2a58466276b9f870b8cb278a9d84",
    ),
];

pub(super) fn fetch(target: &str) -> Result<(), String> {
    fetch_to(target, &bundle_directory(&repository_root(), target))
}

pub(super) fn bundle_directory(root: &Path, target: &str) -> PathBuf {
    root.join("toolchain/pdfium-targets").join(target)
}

pub(super) fn fetch_to(target: &str, bundle: &Path) -> Result<(), String> {
    let (_, platform, hash) = TARGETS
        .iter()
        .find(|row| row.0 == target)
        .ok_or_else(|| format!("PDFium has no pinned binary for {target}"))?;
    let root = repository_root();
    let cache = root.join("toolchain/cache");
    fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let archive = cache.join(format!("pdfium-{platform}-{VERSION}.tgz"));
    let url = format!(
        "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium/{VERSION}/pdfium-{platform}.tgz"
    );
    if !archive.exists() || sha256(&archive)? != *hash {
        download(&url, &archive)?;
    }
    verify_hash(&archive, hash)?;
    let listing = run_output(
        Command::new("tar").arg("-tf").arg(&archive),
        "listing PDFium",
    )?;
    let listing = String::from_utf8(listing.stdout).map_err(|e| e.to_string())?;
    validate_archive_listing(&listing)?;
    let types = run_output(
        Command::new("tar").arg("-tvf").arg(&archive),
        "checking PDFium archive",
    )?;
    validate_archive_entry_types(&String::from_utf8_lossy(&types.stdout))?;
    let lib = if target.contains("apple") {
        "libpdfium.dylib"
    } else if target.contains("windows") {
        "pdfium.dll"
    } else {
        "libpdfium.so"
    };
    let member = find_unique_member(&listing, OsStr::new(lib))?;
    let parent = bundle
        .parent()
        .ok_or("PDFium bundle has no parent directory")?;
    let staged = payloads::temporary_tree(parent)?;
    fs::create_dir(staged.path().join("licenses")).map_err(|error| error.to_string())?;
    let binary = staged.path().join(lib);
    extract_member_to_file(&archive, &member, &binary, false)?;
    if cfg!(target_os = "macos") && target.ends_with("apple-darwin") {
        macos::verify_architectures(&binary, target)?;
        macos::verify_deployment_target(&binary)?;
    }
    for name in listing.lines().filter(|name| {
        *name == "LICENSE" || (name.starts_with("licenses/") && !name.ends_with('/'))
    }) {
        extract_member_to_file(&archive, name, &staged.path().join(name), false)?;
    }
    let provenance = format!(
        "PDFium chromium/{VERSION}\n\
         Target: {target}\n\
         Source: {url}\n\
         Archive SHA-256: {hash}\n\
         Binding: pdfium-render {BINDING_VERSION}, pdfium_{VERSION}\n\
         Native and dependency licenses accompany this library.\n"
    );
    fs::write(staged.path().join("PROVENANCE.txt"), provenance)
        .map_err(|error| error.to_string())?;
    payloads::publish_tree(staged, bundle)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fetches_for_distinct_architectures_have_distinct_development_directories() {
        let root = Path::new("workspace");
        let mut directories = std::collections::HashSet::new();
        for (target, _, _) in TARGETS {
            let directory = bundle_directory(root, target);
            assert_eq!(
                directory,
                root.join("toolchain/pdfium-targets").join(target)
            );
            assert!(
                directories.insert(directory),
                "fetching another target must not replace the host library"
            );
        }
    }

    #[test]
    fn packaged_release_matches_the_app_binding() {
        let dependency = include_str!("../../Cargo.toml")
            .lines()
            .find(|line| line.starts_with("pdfium-render = "))
            .expect("app manifest has a pdfium-render dependency");
        assert!(dependency.contains(&format!(r#"version = "={BINDING_VERSION}""#)));
        assert!(dependency.contains(&format!(r#""pdfium_{VERSION}""#)));
        assert!(dependency.contains("default-features = false"));
        assert!(dependency.contains(r#""thread_safe""#));
    }

    #[test]
    fn pins_cover_supported_desktop_architectures() {
        assert_eq!(TARGETS.len(), 6);
        for (target, _, hash) in TARGETS {
            assert_eq!(TARGETS.iter().filter(|r| r.0 == *target).count(), 1);
            assert_eq!(hash.len(), 64);
            assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
        }
    }
}
