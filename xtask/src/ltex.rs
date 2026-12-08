//! Self-contained LTeX+ package: one shared server and one Java runtime per CPU.
use super::*;
use flate2::read::GzDecoder;
use std::{
    collections::BTreeSet,
    io::{Read, Write},
};

#[path = "../../build_support/ltex_manifest.rs"]
mod manifest;
use manifest::UpstreamKind;

const DESTINATION: &str = "toolchain/ltex";
const MAX_NOTICE_BYTES: u64 = 16 * 1024 * 1024;
const COMPRESSION_LEVEL: i32 = 9;
const LICENSE_SHA256: &str = "94536a6248d4b2c02844716045ea6e4c3fb46ab799bc8fa1d200a21a857e48f7";
const ACKNOWLEDGMENTS_SHA256: &str =
    "59398f0e2158b1fd3d817633b6d3c89d798c2046167607ba2cdfbf429ffc5b47";
const MAX_JAVA_RELEASE_BYTES: u64 = 16 * 1024;

pub(super) fn stage(target: &str) -> Result<(), String> {
    let targets = macos::targets(target);
    if targets
        .iter()
        .any(|target| manifest::java_upstream(target).is_none())
    {
        return Err(format!("Bundled LTeX+ does not support {target}"));
    }
    let root = repository_root();
    let destination = root.join(DESTINATION);
    if verify_tree(&destination, &targets, false).is_ok() {
        return Ok(());
    }
    let cache = root.join("toolchain/cache");
    fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let staged = payloads::temporary_tree(&root.join("toolchain"))?;
    let mut files = vec![stage_archive(&cache, staged.path(), None)?];
    for target in &targets {
        files.push(stage_archive(&cache, staged.path(), Some(target))?);
    }
    let package = manifest::Manifest {
        format: manifest::FORMAT,
        version: manifest::VERSION.into(),
        jdk_directory: manifest::JDK_DIRECTORY.into(),
        files,
    };
    package.validate()?;
    fs::write(
        staged.path().join(manifest::MANIFEST_NAME),
        serde_json::to_vec_pretty(&package).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        staged.path().join("PROVENANCE.json"),
        serde_json::to_vec_pretty(&provenance(&targets)?).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    verify_tree(staged.path(), &targets, true)?;
    let bytes: u64 = package.files.iter().map(|file| file.compressed_bytes).sum();
    println!(
        "LTeX+ {} with Temurin {}: {} MiB compressed, shared server stored once",
        manifest::VERSION,
        manifest::JAVA_RUNTIME_VERSION,
        bytes / 1024 / 1024
    );
    payloads::publish_tree(staged, &destination)
}

pub(super) fn verify(resources: &Path, target: &str) -> Result<(), String> {
    verify_tree(&resources.join("ltex"), &macos::targets(target), true)
}
fn stage_archive(
    cache: &Path,
    destination: &Path,
    target: Option<&str>,
) -> Result<manifest::Asset, String> {
    let (kind, source, name) = match target {
        Some(target) => (
            UpstreamKind::Java,
            manifest::java_upstream(target)
                .ok_or_else(|| format!("Bundled Java does not support {target}"))?,
            format!("{target}.tar"),
        ),
        None => (
            UpstreamKind::Server,
            manifest::SERVER_UPSTREAM,
            manifest::SHARED_NAME.into(),
        ),
    };
    let archive = cache.join(source.archive);
    if verify_upstream(&archive, source).is_err() {
        download(&source.url(), &archive)?;
    }
    verify_upstream(&archive, source)?;
    let input = fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut raw = tempfile::NamedTempFile::new_in(destination).map_err(|e| e.to_string())?;
    normalize_archive(GzDecoder::new(input), &mut raw, destination, kind)?;
    compress(raw.path(), destination, &name, target)
}

fn provenance(targets: &[&str]) -> Result<serde_json::Value, String> {
    let pin = |source: manifest::Upstream| {
        serde_json::json!({
            "url": source.url(),
            "bytes": source.bytes,
            "sha256": source.sha256,
            "published_at": source.published_at,
        })
    };
    let java = targets
        .iter()
        .map(|target| {
            let source = manifest::java_upstream(target)
                .ok_or_else(|| format!("Bundled Java does not support {target}"))?;
            Ok(serde_json::json!({"target":target, "asset": pin(source)}))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(serde_json::json!({
        "name": "LTeX+",
        "version": manifest::VERSION,
        "source": manifest::SOURCE_URL,
        "release": format!("https://github.com/ltex-plus/ltex-ls-plus/releases/tag/{}", manifest::VERSION),
        "license": "MPL-2.0. Upstream ACKNOWLEDGMENTS.md retains dependency notices.",
        "packaging": "The common server and architecture-specific Java Home are from pinned official releases. Archive paths and metadata are normalized.",
        "upstream": pin(manifest::SERVER_UPSTREAM),
        "java": {
            "name": "Eclipse Temurin",
            "runtime_version": manifest::JAVA_RUNTIME_VERSION,
            "license": "GPL-2.0-only WITH Classpath-exception-2.0. The Java Home retains its legal directory.",
            "source": {
                "url": manifest::JAVA_SOURCE_URL,
                "sha256": manifest::JAVA_SOURCE_SHA256,
            },
            "upstream": java,
        },
    }))
}

fn verify_upstream(path: &Path, source: manifest::Upstream) -> Result<(), String> {
    if !fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.file_type().is_file() && metadata.len() == source.bytes)
    {
        return Err(format!(
            "LTeX+ archive is missing or has an invalid size: {}",
            path.display()
        ));
    }
    verify_hash(path, source.sha256)
}

fn validate_link(path: &Path, target: &Path) -> Result<(), String> {
    if !path.starts_with(manifest::JDK_DIRECTORY) || target.is_absolute() {
        return Err("LTeX+ archive contains an unsafe link".into());
    }
    let mut resolved = path.parent().unwrap().to_path_buf();
    for component in target.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(value) => resolved.push(value),
            Component::ParentDir if resolved.components().count() > 1 => {
                resolved.pop();
            }
            _ => return Err("LTeX+ archive link escapes its Java runtime".into()),
        }
    }
    Ok(())
}
fn normalize_archive(
    reader: impl Read,
    writer: impl Write,
    notices: &Path,
    upstream_kind: UpstreamKind,
) -> Result<(), String> {
    let mut source = tar::Archive::new(reader);
    let mut normalized = tar::Builder::new(writer);
    let mut seen = BTreeSet::new();
    let mut regular_files = BTreeSet::new();
    let mut total = 0u64;
    for entry in source.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let original = entry.path().map_err(|e| e.to_string())?.into_owned();
        let kind = entry.header().entry_type();
        if !kind.is_file() && !kind.is_dir() && !kind.is_symlink() {
            return Err("LTeX+ archive contains an unsupported entry".into());
        }
        let bytes = entry.size();
        total = total
            .checked_add(bytes)
            .ok_or("LTeX+ archive is too large")?;
        if total > manifest::MAX_ARCHIVE_BYTES {
            return Err("LTeX+ archive is too large".into());
        }
        let Some(relative) = manifest::upstream_member(&original, upstream_kind)? else {
            continue;
        };
        let name = relative
            .to_str()
            .ok_or("LTeX+ archive filename is not UTF-8")?;
        if !seen.insert(relative.clone()) {
            return Err("LTeX+ archive contains duplicate paths".into());
        }
        let mode = if kind.is_dir()
            || kind.is_symlink()
            || entry.header().mode().map_err(|e| e.to_string())? & 0o111 != 0
        {
            0o755
        } else {
            0o644
        };
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(kind);
        header.set_mode(mode);
        header.set_uid(0);
        header.set_gid(0);
        header.set_mtime(0);
        header.set_size(bytes);
        if kind.is_symlink() {
            let link = entry
                .link_name()
                .map_err(|e| e.to_string())?
                .ok_or("LTeX+ archive link has no target")?
                .into_owned();
            validate_link(&relative, &link)?;
            header.set_link_name(&link).map_err(|e| e.to_string())?;
            header.set_size(0);
            normalized
                .append_data(&mut header, &relative, std::io::empty())
                .map_err(|e| e.to_string())?;
        } else if kind.is_file()
            && matches!(upstream_kind, UpstreamKind::Server)
            && matches!(name, "LICENSE.md" | "ACKNOWLEDGMENTS.md")
        {
            if bytes > MAX_NOTICE_BYTES {
                return Err("LTeX+ notice is too large".into());
            }
            let mut contents = Vec::new();
            entry
                .read_to_end(&mut contents)
                .map_err(|e| e.to_string())?;
            fs::write(notices.join(&relative), &contents).map_err(|e| e.to_string())?;
            normalized
                .append_data(&mut header, &relative, &contents[..])
                .map_err(|e| e.to_string())?;
        } else {
            normalized
                .append_data(&mut header, &relative, &mut entry)
                .map_err(|e| e.to_string())?;
        }
        if kind.is_file() {
            regular_files.insert(name.to_owned());
        }
    }
    normalized.finish().map_err(|e| e.to_string())?;
    if matches!(upstream_kind, UpstreamKind::Server)
        && (!regular_files.contains(manifest::LAUNCHER)
            || !regular_files.contains("LICENSE.md")
            || !regular_files.contains("ACKNOWLEDGMENTS.md")
            || !regular_files
                .iter()
                .any(|path| path.starts_with("lib/") && path.ends_with(".jar")))
    {
        return Err("LTeX+ archive is missing its server or license files".into());
    }
    Ok(())
}

fn compress(
    source: &Path,
    destination: &Path,
    name: &str,
    target: Option<&str>,
) -> Result<manifest::Asset, String> {
    let archive = destination.join(format!("{name}.zst"));
    let mut file = fs::File::open(source).map_err(|e| e.to_string())?;
    let bytes = file.metadata().map_err(|e| e.to_string())?.len();
    let mut encoder = zstd::stream::write::Encoder::new(
        fs::File::create(&archive).map_err(|e| e.to_string())?,
        COMPRESSION_LEVEL,
    )
    .map_err(|e| e.to_string())?;
    encoder
        .include_checksum(true)
        .and_then(|_| encoder.window_log(payloads::codec::WINDOW_LOG))
        .and_then(|_| encoder.set_pledged_src_size(Some(bytes)))
        .map_err(|e| e.to_string())?;
    std::io::copy(&mut file, &mut encoder).map_err(|e| e.to_string())?;
    encoder.finish().map_err(|e| e.to_string())?;
    Ok(manifest::Asset {
        name: name.into(),
        target: target.map(str::to_owned),
        bytes,
        sha256: sha256(source)?,
        compressed_bytes: fs::metadata(&archive).map_err(|e| e.to_string())?.len(),
        compressed_sha256: sha256(&archive)?,
    })
}
fn verify_tree(directory: &Path, targets: &[&str], full: bool) -> Result<(), String> {
    let manifest_path = directory.join(manifest::MANIFEST_NAME);
    if !fs::symlink_metadata(&manifest_path)
        .is_ok_and(|m| m.file_type().is_file() && m.len() <= manifest::MAX_MANIFEST_BYTES)
    {
        return Err("LTeX+ package manifest is missing or invalid".into());
    }
    let package = manifest::Manifest::parse(&fs::read(manifest_path).map_err(|e| e.to_string())?)?;
    if targets.len() + 1 != package.files.len()
        || targets.iter().any(|target| !package.has_target(target))
    {
        return Err("LTeX+ package is missing a required Mac runtime".into());
    }
    let expected: BTreeSet<_> = [
        manifest::MANIFEST_NAME.to_owned(),
        "LICENSE.md".into(),
        "ACKNOWLEDGMENTS.md".into(),
        "PROVENANCE.json".into(),
    ]
    .into_iter()
    .chain(package.files.iter().map(manifest::Asset::archive_name))
    .collect();
    let actual: BTreeSet<_> = fs::read_dir(directory)
        .map_err(|e| e.to_string())?
        .map(|entry| {
            entry.map_err(|e| e.to_string()).and_then(|entry| {
                entry
                    .file_name()
                    .into_string()
                    .map_err(|_| "LTeX+ package filename is invalid".to_owned())
            })
        })
        .collect::<Result<_, _>>()?;
    if actual != expected {
        return Err("LTeX+ package contains missing or unexpected files".into());
    }
    for name in ["LICENSE.md", "ACKNOWLEDGMENTS.md", "PROVENANCE.json"] {
        let path = directory.join(name);
        if !fs::symlink_metadata(&path)
            .is_ok_and(|m| m.file_type().is_file() && (1..=MAX_NOTICE_BYTES).contains(&m.len()))
        {
            return Err(format!("LTeX+ package is missing {name}"));
        }
    }
    verify_hash(&directory.join("LICENSE.md"), LICENSE_SHA256)?;
    verify_hash(
        &directory.join("ACKNOWLEDGMENTS.md"),
        ACKNOWLEDGMENTS_SHA256,
    )?;
    let actual_provenance: serde_json::Value = serde_json::from_slice(
        &fs::read(directory.join("PROVENANCE.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|_| "LTeX+ package provenance is invalid".to_owned())?;
    if actual_provenance != provenance(targets)? {
        return Err("LTeX+ package provenance does not match the pinned archives".into());
    }
    for asset in &package.files {
        let path = directory.join(asset.archive_name());
        if !fs::symlink_metadata(&path)
            .is_ok_and(|m| m.file_type().is_file() && m.len() == asset.compressed_bytes)
        {
            return Err(format!("LTeX+ package is missing {}", asset.archive_name()));
        }
        verify_hash(&path, &asset.compressed_sha256)?;
        if full {
            if let Some(target) = asset.target.as_deref() {
                verify_native_archive(&path, asset, target)?;
            } else {
                payloads::codec::decode(
                    fs::File::open(&path).map_err(|e| e.to_string())?,
                    asset.bytes,
                    &asset.sha256,
                    &mut std::io::sink(),
                )
                .map_err(|e| format!("Invalid LTeX+ archive: {e}"))?;
            }
        }
    }
    Ok(())
}

fn verify_native_archive(path: &Path, asset: &manifest::Asset, target: &str) -> Result<(), String> {
    let mut raw = tempfile::tempfile().map_err(|e| e.to_string())?;
    payloads::codec::decode(
        fs::File::open(path).map_err(|e| e.to_string())?,
        asset.bytes,
        &asset.sha256,
        &mut raw,
    )
    .map_err(|e| e.to_string())?;
    use std::io::Seek;
    raw.rewind().map_err(|e| e.to_string())?;
    let mut archive = tar::Archive::new(raw);
    let mut remaining = BTreeSet::from([
        "bin/java",
        "lib/libjli.dylib",
        "lib/server/libjvm.dylib",
        "release",
        "legal/java.base/LICENSE",
    ]);
    let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut seen = BTreeSet::new();
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path().map_err(|e| e.to_string())?.into_owned();
        let relative = path
            .strip_prefix(manifest::JDK_DIRECTORY)
            .map_err(|_| "LTeX+ Java archive has an unexpected root")?;
        let name = relative.to_str().ok_or("LTeX+ Java path is not UTF-8")?;
        if !seen.insert(path.clone()) {
            return Err("LTeX+ Java archive contains duplicate paths".into());
        }
        if !remaining.remove(name) {
            continue;
        }
        if !entry.header().entry_type().is_file() || entry.size() == 0 {
            return Err(format!("LTeX+ Java file {name} is missing or invalid"));
        }
        match name {
            "release" => {
                if entry.size() > MAX_JAVA_RELEASE_BYTES {
                    return Err("LTeX+ Java release metadata is too large".into());
                }
                let mut release = String::new();
                entry
                    .read_to_string(&mut release)
                    .map_err(|e| e.to_string())?;
                if !manifest::java_release_matches(&release) {
                    return Err("LTeX+ Java release does not match the pinned runtime".into());
                }
            }
            "legal/java.base/LICENSE" => {}
            _ => {
                let binary = scratch.path().join(relative.file_name().unwrap());
                let mut output = fs::File::create(&binary).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut output).map_err(|e| e.to_string())?;
                drop(output);
                macos::verify_architectures(&binary, target)?;
                let deployment = run_output(
                    Command::new("vtool").arg("-show-build").arg(&binary),
                    "checking the LTeX+ Java deployment target",
                )?;
                verify_deployment_target(&deployment.stdout)?;
            }
        }
    }
    if !remaining.is_empty() {
        return Err(
            "LTeX+ Java runtime is missing required binaries, release metadata or license".into(),
        );
    }
    Ok(())
}

fn verify_deployment_target(report: &[u8]) -> Result<(), String> {
    let report = std::str::from_utf8(report).map_err(|e| e.to_string())?;
    let version = report
        .lines()
        .find_map(|line| line.trim().strip_prefix("minos "))
        .ok_or("LTeX+ Java has no minimum macOS deployment target")?;
    let mut minimum = [0u32; 3];
    for (index, part) in version.trim().split('.').enumerate() {
        *minimum
            .get_mut(index)
            .ok_or("LTeX+ Java minimum macOS deployment target is invalid")? = part
            .parse()
            .map_err(|_| "LTeX+ Java minimum macOS deployment target is invalid")?;
    }
    if minimum > [12, 0, 0] {
        return Err(format!(
            "LTeX+ Java requires macOS {version}, above tiptoptyp's macOS 12.0 deployment target"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tar_fixture(prefix: &str, entries: &[(&str, &str)]) -> Vec<u8> {
        let mut archive = tar::Builder::new(Vec::new());
        for (name, contents) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_mode(0o755);
            header.set_size(contents.len() as u64);
            archive
                .append_data(&mut header, format!("{prefix}/{name}"), contents.as_bytes())
                .unwrap();
        }
        archive.into_inner().unwrap()
    }

    fn archive_files(archive: &[u8]) -> std::collections::BTreeMap<PathBuf, String> {
        tar::Archive::new(archive)
            .entries()
            .unwrap()
            .map(|entry| {
                let mut entry = entry.unwrap();
                let name = entry.path().unwrap().into_owned();
                let mut contents = String::new();
                entry.read_to_string(&mut contents).unwrap();
                (name, contents)
            })
            .collect()
    }

    #[test]
    fn java_notice_links_are_contained_and_shared_server_links_rejected() {
        let path = Path::new(manifest::JDK_DIRECTORY).join("legal/java.compiler/LICENSE");
        validate_link(&path, Path::new("../java.base/LICENSE")).unwrap();
        for target in ["/tmp/license", "../../../outside"] {
            assert!(validate_link(&path, Path::new(target)).is_err());
        }
        assert!(validate_link(Path::new("bin/ltex-ls-plus"), Path::new("elsewhere")).is_err());
    }

    #[test]
    fn official_server_and_java_home_normalize_to_separate_archives() {
        let directory = tempfile::tempdir().unwrap();
        let server = tar_fixture(
            &format!("ltex-ls-plus-{}", manifest::VERSION),
            &[
                ("bin/ltex-ls-plus", "#!/bin/sh\n"),
                ("lib/server.jar", "jar content"),
                ("LICENSE.md", "License"),
                ("ACKNOWLEDGMENTS.md", "Notices"),
            ],
        );
        let java = tar_fixture(
            &format!("{}-jre", manifest::JDK_DIRECTORY),
            &[
                ("Contents/Info.plist", "macOS wrapper metadata"),
                ("Contents/Home/bin/java", "native java"),
                ("Contents/Home/legal/java.base/LICENSE", "Java license"),
            ],
        );
        let mut shared = Vec::new();
        normalize_archive(
            &server[..],
            &mut shared,
            directory.path(),
            UpstreamKind::Server,
        )
        .unwrap();
        let mut native = Vec::new();
        normalize_archive(&java[..], &mut native, directory.path(), UpstreamKind::Java).unwrap();

        let shared = archive_files(&shared);
        assert_eq!(shared[Path::new("lib/server.jar")], "jar content");
        assert_eq!(shared.len(), 4);
        let native = archive_files(&native);
        let home = Path::new(manifest::JDK_DIRECTORY);
        assert_eq!(native[&home.join("bin/java")], "native java");
        assert_eq!(
            native[&home.join("legal/java.base/LICENSE")],
            "Java license"
        );
        assert_eq!(
            native.len(),
            2,
            "macOS wrapper entries are not in Java Home"
        );
        assert_eq!(
            fs::read(directory.path().join("LICENSE.md")).unwrap(),
            b"License"
        );
    }

    #[test]
    fn duplicate_paths_and_java_members_in_the_server_are_rejected() {
        let directory = tempfile::tempdir().unwrap();
        let prefix = format!("ltex-ls-plus-{}", manifest::VERSION);
        for extra in [
            ("LICENSE.md", "duplicate"),
            ("jdk-21.0.10+7/bin/java", "unexpected Java"),
        ] {
            let entries = [
                ("bin/ltex-ls-plus", "#!/bin/sh\n"),
                ("lib/server.jar", "jar content"),
                ("LICENSE.md", "License"),
                ("ACKNOWLEDGMENTS.md", "Notices"),
                extra,
            ];
            let archive = tar_fixture(&prefix, &entries);
            assert!(
                normalize_archive(
                    &archive[..],
                    Vec::new(),
                    directory.path(),
                    UpstreamKind::Server,
                )
                .is_err()
            );
        }
    }

    #[test]
    fn java_binaries_keep_the_mac_deployment_floor() {
        for accepted in ["11.0", "12.0", "12.0.0"] {
            let report = format!("platform MACOS\n minos {accepted}\n sdk 15.0");
            verify_deployment_target(report.as_bytes()).unwrap();
        }
        for rejected in ["12.0.1", "13.0", "invalid", "12.0.0.1"] {
            let report = format!("platform MACOS\n minos {rejected}\n sdk 15.0");
            assert!(verify_deployment_target(report.as_bytes()).is_err());
        }
        assert!(verify_deployment_target(b"platform MACOS\n sdk 15.0").is_err());
    }
}
