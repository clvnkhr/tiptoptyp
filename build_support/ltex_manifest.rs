//! Pinned, self-contained LTeX+ server and Java runtime package contract.
#![allow(dead_code)] // Runtime and packaging use different parts of this contract.
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Component, Path, PathBuf},
};

pub const FORMAT: u32 = 1;
pub const VERSION: &str = "19.0.0";
pub const JDK_DIRECTORY: &str = "jdk-25.0.5.1+2";
pub const JAVA_VERSION: &str = "25.0.5.1";
pub const JAVA_RUNTIME_VERSION: &str = "25.0.5.1+2-LTS";
pub const MANIFEST_NAME: &str = "manifest.json";
pub const SHARED_NAME: &str = "shared.tar";
pub const LAUNCHER: &str = "bin/ltex-ls-plus";
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
pub const MAX_ARCHIVE_BYTES: u64 = 1024 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub const MACOS_TARGETS: [&str; 2] = ["aarch64-apple-darwin", "x86_64-apple-darwin"];
pub const SOURCE_URL: &str = "https://github.com/ltex-plus/ltex-ls-plus/tree/19.0.0";

#[derive(Clone, Copy, Debug)]
pub struct Upstream {
    repository: &'static str,
    tag: &'static str,
    pub archive: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
    /// The last update to the pinned asset, as reported by the release API.
    pub published_at: &'static str,
}
impl Upstream {
    pub fn url(self) -> String {
        format!(
            "https://github.com/{}/releases/download/{}/{}",
            self.repository, self.tag, self.archive
        )
    }
}

pub const SERVER_UPSTREAM: Upstream = Upstream {
    repository: "ltex-plus/ltex-ls-plus",
    tag: VERSION,
    archive: "ltex-ls-plus-19.0.0.tar.gz",
    bytes: 266_848_008,
    sha256: "02755a7ec52a1287df605a7cbb479a5561ef96a89020e51b5a1e6cb24171d6de",
    published_at: "2026-11-23T21:06:06Z",
};
pub const JAVA_SOURCE_URL: &str = "https://github.com/adoptium/temurin25-binaries/releases/download/jdk-25.0.5.1%2B2/OpenJDK25U-jdk-sources_25.0.5.1_2.tar.gz";
pub const JAVA_SOURCE_SHA256: &str =
    "3fb4af3a690f6c0f47462f3f813a8f09dc4a237f0c6ab462a764f15bc15313a7";

pub fn java_upstream(target: &str) -> Option<Upstream> {
    let (archive, bytes, sha256, published_at) = match target {
        "aarch64-apple-darwin" => (
            "OpenJDK25U-jre_aarch64_mac_hotspot_25.0.5.1_2.tar.gz",
            56_303_568,
            "70adbb3ce5cf924c8b60dd84272fdd5fba6d021014aa0c1f5cf66a198bd270c5",
            "2026-11-18T19:34:31Z",
        ),
        "x86_64-apple-darwin" => (
            "OpenJDK25U-jre_x64_mac_hotspot_25.0.5.1_2.tar.gz",
            42_215_950,
            "fac7e81bba96b45cfc3381dbc8bbca6ffd129e3e30aed70493245b61dde7d639",
            "2026-11-20T11:49:30Z",
        ),
        _ => return None,
    };
    Some(Upstream {
        repository: "adoptium/temurin25-binaries",
        tag: "jdk-25.0.5.1%2B2",
        archive,
        bytes,
        sha256,
        published_at,
    })
}

pub fn java_release_matches(release: &str) -> bool {
    [
        ("IMPLEMENTOR", "Eclipse Adoptium"),
        ("JAVA_VERSION", JAVA_VERSION),
        ("JAVA_RUNTIME_VERSION", JAVA_RUNTIME_VERSION),
    ]
    .into_iter()
    .all(|(key, expected)| {
        let mut values = release
            .lines()
            .filter_map(|line| line.split_once('='))
            .filter_map(|(name, value)| (name == key).then_some(value));
        values
            .next()
            .and_then(|value| value.strip_prefix('"')?.strip_suffix('"'))
            == Some(expected)
            && values.next().is_none()
    })
}

#[derive(Clone, Copy, Debug)]
pub enum UpstreamKind {
    Server,
    Java,
}

pub fn is_server_member(path: &Path) -> bool {
    matches!(
        path.iter().next().and_then(|part| part.to_str()),
        Some("bin" | "lib" | "LICENSE.md" | "ACKNOWLEDGMENTS.md" | "README.md" | "changelog.xml")
    )
}

pub fn upstream_member(path: &Path, kind: UpstreamKind) -> Result<Option<PathBuf>, String> {
    let mut relative = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(part) => relative.push(part),
            _ => return Err("LTeX+ archive contains an unsafe path.".into()),
        }
    }
    if relative.as_os_str().is_empty() {
        return Ok(None);
    }
    match kind {
        UpstreamKind::Server => {
            let server = relative
                .strip_prefix(format!("ltex-ls-plus-{VERSION}"))
                .map_err(|_| "LTeX+ archive has an unexpected root.")?;
            if server.as_os_str().is_empty() {
                return Ok(None);
            }
            if !is_server_member(server) {
                return Err("LTeX+ archive contains an unexpected file.".into());
            }
            Ok(Some(server.to_owned()))
        }
        UpstreamKind::Java => {
            let bundle = relative
                .strip_prefix(format!("{JDK_DIRECTORY}-jre"))
                .map_err(|_| "Java archive has an unexpected root.")?;
            if let Ok(home) = bundle.strip_prefix("Contents/Home") {
                return Ok(Some(Path::new(JDK_DIRECTORY).join(home)));
            }
            // The embedded launcher uses JAVA_HOME directly. Bundle resources
            // outside that directory describe the distributable macOS wrapper.
            match bundle.to_str() {
                Some(
                    ""
                    | "Contents"
                    | "Contents/Info.plist"
                    | "Contents/_CodeSignature"
                    | "Contents/_CodeSignature/CodeResources"
                    | "Contents/MacOS"
                    | "Contents/MacOS/libjli.dylib",
                ) => Ok(None),
                _ => Err("Java archive contains an unexpected bundle member.".into()),
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: u32,
    pub version: String,
    pub jdk_directory: String,
    pub files: Vec<Asset>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    /// Raw tar filename; its packaged file appends `.zst`.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    pub bytes: u64,
    pub sha256: String,
    pub compressed_bytes: u64,
    pub compressed_sha256: String,
}
impl Asset {
    pub fn archive_name(&self) -> String {
        format!("{}.zst", self.name)
    }
}
impl Manifest {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() as u64 > MAX_MANIFEST_BYTES {
            return Err("LTeX+ manifest is too large".into());
        }
        let manifest: Self =
            serde_json::from_slice(bytes).map_err(|_| "LTeX+ manifest is invalid".to_owned())?;
        manifest.validate()?;
        Ok(manifest)
    }
    pub fn files_for_target<'a>(&'a self, target: &'a str) -> impl Iterator<Item = &'a Asset> + 'a {
        self.files
            .iter()
            .filter(move |file| file.target.as_deref().is_none_or(|value| value == target))
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.format != FORMAT || self.version != VERSION || self.jdk_directory != JDK_DIRECTORY {
            return Err("LTeX+ package version is unsupported".into());
        }
        let mut seen = BTreeSet::new();
        let mut total = 0u64;
        for file in &self.files {
            let valid_name = match file.target.as_deref() {
                None => file.name == SHARED_NAME,
                Some(target) => {
                    MACOS_TARGETS.contains(&target) && file.name == format!("{target}.tar")
                }
            };
            if !valid_name
                || !seen.insert(file.target.as_deref())
                || !(1..=MAX_ARCHIVE_BYTES).contains(&file.bytes)
                || !(1..=MAX_ARCHIVE_BYTES).contains(&file.compressed_bytes)
                || !valid_hash(&file.sha256)
                || !valid_hash(&file.compressed_sha256)
            {
                return Err("LTeX+ archive entry is invalid".into());
            }
            total = total
                .checked_add(file.bytes)
                .ok_or("LTeX+ package is too large")?;
        }
        if !seen.contains(&None) || seen.len() < 2 || total > MAX_TOTAL_BYTES {
            return Err(
                "LTeX+ package must contain shared server files and a Mac Java runtime".into(),
            );
        }
        Ok(())
    }
    pub fn has_target(&self, target: &str) -> bool {
        self.files
            .iter()
            .any(|file| file.target.as_deref() == Some(target))
    }
}
fn valid_hash(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn manifest() -> Manifest {
        Manifest {
            format: FORMAT,
            version: VERSION.into(),
            jdk_directory: JDK_DIRECTORY.into(),
            files: std::iter::once((None, SHARED_NAME.to_owned()))
                .chain(
                    MACOS_TARGETS.map(|target| (Some(target.to_owned()), format!("{target}.tar"))),
                )
                .map(|(target, name)| Asset {
                    name,
                    target,
                    bytes: 10,
                    sha256: "a".repeat(64),
                    compressed_bytes: 8,
                    compressed_sha256: "b".repeat(64),
                })
                .collect(),
        }
    }
    #[test]
    fn downloaded_archives_keep_server_and_java_roots_separate() {
        let server = format!("ltex-ls-plus-{VERSION}");
        let java = format!("{JDK_DIRECTORY}-jre/Contents");
        assert_eq!(
            upstream_member(
                Path::new(&format!("{server}/{LAUNCHER}")),
                UpstreamKind::Server
            )
            .unwrap(),
            Some(PathBuf::from(LAUNCHER))
        );
        assert_eq!(
            upstream_member(
                Path::new(&format!("{java}/Home/legal/java.base/LICENSE")),
                UpstreamKind::Java
            )
            .unwrap(),
            Some(Path::new(JDK_DIRECTORY).join("legal/java.base/LICENSE"))
        );
        assert_eq!(
            upstream_member(Path::new(&format!("{java}/Info.plist")), UpstreamKind::Java).unwrap(),
            None
        );
        for member in [
            format!("{server}/{LAUNCHER}"),
            format!("{java}/Home/../outside"),
        ] {
            assert!(upstream_member(Path::new(&member), UpstreamKind::Java).is_err());
        }
        assert!(
            upstream_member(
                Path::new(&format!("{java}/Home/bin/java")),
                UpstreamKind::Server
            )
            .is_err()
        );
    }

    #[test]
    fn java_identity_requires_the_expected_vendor_and_exact_build() {
        let release = format!(
            "JAVA_VERSION=\"{JAVA_VERSION}\"\nJAVA_RUNTIME_VERSION=\"{JAVA_RUNTIME_VERSION}\"\nIMPLEMENTOR=\"Eclipse Adoptium\"\n"
        );
        assert!(java_release_matches(&release));
        assert!(!java_release_matches(
            &release.replace(JAVA_RUNTIME_VERSION, JAVA_VERSION)
        ));
        assert!(!java_release_matches(
            &release.replace("Eclipse Adoptium", "Other Vendor")
        ));
        assert!(!java_release_matches(&format!(
            "{release}JAVA_VERSION=\"21\"\n"
        )));
    }

    #[test]
    fn package_selects_shared_files_and_only_the_matching_java_runtime() {
        let package = manifest();
        package.validate().unwrap();
        for target in MACOS_TARGETS {
            assert!(package.has_target(target));
            let files: Vec<_> = package.files_for_target(target).collect();
            assert_eq!(files.len(), 2);
            assert_eq!(files[0].archive_name(), "shared.tar.zst");
            assert_eq!(files[1].archive_name(), format!("{target}.tar.zst"));
            assert!(
                java_upstream(target)
                    .unwrap()
                    .url()
                    .ends_with(java_upstream(target).unwrap().archive)
            );
        }
        let mut single = package.clone();
        single.files.pop();
        single.validate().unwrap();
        assert!(!single.has_target(MACOS_TARGETS[1]));
    }
    #[test]
    fn rejects_missing_shared_runtime_duplicates_paths_and_bad_hashes() {
        let package = manifest();
        for index in [0, 1] {
            let mut broken = package.clone();
            if index == 0 {
                broken.files.remove(0);
            } else {
                broken.files.truncate(1);
            }
            assert!(broken.validate().is_err());
        }
        let mut broken = package.clone();
        broken.files.push(broken.files[0].clone());
        assert!(broken.validate().is_err());
        for name in [
            "../shared.tar",
            "/shared.tar",
            "shared.tar.zst",
            "runtime.tar",
        ] {
            let mut broken = package.clone();
            broken.files[0].name = name.into();
            assert!(broken.validate().is_err());
        }
        for hash in ["A".repeat(64), "g".repeat(64), "a".repeat(63)] {
            let mut broken = package.clone();
            broken.files[0].sha256 = hash;
            assert!(broken.validate().is_err());
        }
        let mut broken = package.clone();
        broken.files[1].target = Some("../x86_64-apple-darwin".into());
        assert!(broken.validate().is_err());
        let mut broken = package;
        broken.jdk_directory = "../../java".into();
        assert!(broken.validate().is_err());
    }
}
