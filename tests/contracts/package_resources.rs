#[path = "../../build_support/package_pins.rs"]
mod package_pins;

use std::{collections::BTreeMap, path::Path};

fn resources(value: &toml::Value) -> BTreeMap<String, String> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            (
                entry["src"].as_str().unwrap().to_owned(),
                entry["target"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn production_and_cargo_packages_include_all_font_licenses_and_the_same_resources() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let cargo: toml::Value = toml::from_str(include_str!("../../Cargo.toml")).unwrap();
    let production: toml::Value = toml::from_str(include_str!("../../packager-prod.toml")).unwrap();
    let cargo = resources(&cargo["package"]["metadata"]["packager"]["resources"]);
    let production = resources(&production["resources"]);
    for &(source, target) in package_pins::FONT_LICENSES {
        assert_eq!(
            production.get(source).map(String::as_str),
            Some(target),
            "{source}"
        );
    }
    assert_eq!(
        cargo, production,
        "production and Cargo resource lists diverged"
    );
    assert_eq!(
        production.get("LICENSE").map(String::as_str),
        Some("LICENSE"),
        "packaged apps must include the first-party license"
    );
    assert!(root.join("LICENSE").is_file());
    assert_eq!(
        production
            .get("assets/liquid/SACREMOSES-LICENSE")
            .map(String::as_str),
        Some("licenses/Sacremoses-MIT.txt"),
    );
    assert!(
        production
            .values()
            .all(|target| target != "licenses/Hack-OFL.txt")
    );
    for source in production
        .keys()
        .filter(|source| source.starts_with("assets/"))
    {
        assert!(root.join(source).exists(), "missing resource: {source}");
    }
}

#[test]
fn first_party_packages_declare_the_mit_spdx_license() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for manifest in [
        "Cargo.toml",
        "core/Cargo.toml",
        "xtask/Cargo.toml",
        "scripts/liquid-native-probe/Cargo.toml",
    ] {
        let value: toml::Value =
            toml::from_str(&std::fs::read_to_string(root.join(manifest)).unwrap()).unwrap();
        assert_eq!(
            value["package"]["license"].as_str(),
            Some("MIT"),
            "{manifest} must declare the first-party license"
        );
        assert!(value["package"].get("license-file").is_none());
    }
}

#[test]
fn macos_production_defaults_to_universal_and_canonical_release_output() {
    let cargo: toml::Value = toml::from_str(include_str!("../../Cargo.toml")).unwrap();
    let production: toml::Value = toml::from_str(include_str!("../../packager-prod.toml")).unwrap();
    let metadata = &cargo["package"]["metadata"]["packager"];
    assert_eq!(
        production["target-triple"].as_str(),
        Some("universal-apple-darwin")
    );
    // Cargo's shared metadata must not force a macOS target on Linux/Windows.
    assert!(metadata.get("target-triple").is_none());
    for manifest in [metadata, &production] {
        assert_eq!(manifest["out-dir"].as_str(), Some("target/release"));
        assert_eq!(manifest["binaries-dir"].as_str(), Some("target/release"));
        assert_eq!(
            manifest["macos"]["minimum-system-version"].as_str(),
            Some("12.0"),
            "the app's minimum must include the bundled PDFium requirement"
        );
        assert_eq!(
            manifest["macos"]["info-plist-path"].as_str(),
            Some("packaging/macos-search.plist"),
            "both packaging entry points must include the app's search metadata"
        );
    }
}

#[test]
fn packages_ship_compressed_payload_trees_without_duplicate_raw_binaries_or_assets() {
    let cargo: toml::Value = toml::from_str(include_str!("../../Cargo.toml")).unwrap();
    let production: toml::Value = toml::from_str(include_str!("../../packager-prod.toml")).unwrap();
    for manifest in [&cargo["package"]["metadata"]["packager"], &production] {
        assert!(
            manifest.get("external-binaries").is_none(),
            "external sidecars duplicate the compressed architecture-specific payloads"
        );
        let resources = resources(&manifest["resources"]);
        for (source, target) in [
            ("toolchain/payloads", "toolchain"),
            ("toolchain/shared-assets", "assets"),
            ("toolchain/ltex", "ltex"),
            ("toolchain/pdfium-notices", "pdfium"),
        ] {
            assert_eq!(resources.get(source).map(String::as_str), Some(target));
        }
        assert!(
            !resources.contains_key("toolchain/liquid")
                && !resources.values().any(|target| target == "liquid"),
            "Liquid's model and native runtimes must be installed on demand"
        );
        for source in resources.keys() {
            assert!(
                !source.starts_with("toolchain/bin")
                    && !source.starts_with("toolchain/pdfium-targets"),
                "uncompressed native runtime duplicated in package resources: {source}"
            );
            assert!(
                ![
                    "ttf", "otf", "onnx", "pt", "bin", "dylib", "dll", "so", "exe"
                ]
                .iter()
                .any(|extension| Path::new(source)
                    .extension()
                    .is_some_and(|value| value == *extension)),
                "shared assets and native runtimes belong in the compressed trees: {source}"
            );
        }
    }
}

fn direct_dependency_version(lock: &toml::Value, parent: &str, name: &str) -> String {
    let packages = lock["package"].as_array().unwrap();
    let parents = packages
        .iter()
        .filter(|package| package["name"].as_str() == Some(parent))
        .collect::<Vec<_>>();
    assert_eq!(parents.len(), 1, "ambiguous runtime package: {parent}");
    let edge = parents[0]["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(toml::Value::as_str)
        .find(|edge| edge.split_whitespace().next() == Some(name))
        .unwrap_or_else(|| panic!("{parent} does not directly depend on {name}"));
    let explicit_version = edge.split_whitespace().nth(1);
    let versions = packages
        .iter()
        .filter(|package| {
            package["name"].as_str() == Some(name)
                && explicit_version
                    .is_none_or(|version| package["version"].as_str() == Some(version))
        })
        .map(|package| package["version"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        versions.len(),
        1,
        "unresolved runtime edge: {parent} -> {edge}"
    );
    versions[0].to_owned()
}

#[test]
fn runtime_version_follows_the_direct_edge_when_transitive_versions_differ() {
    let lock: toml::Value = toml::from_str(
        r#"
        [[package]]
        name = "runtime"
        version = "0.1.0"
        dependencies = ["nix 0.28.0"]
        [[package]]
        name = "nix"
        version = "0.31.3"
        [[package]]
        name = "nix"
        version = "0.28.0"
        "#,
    )
    .unwrap();
    assert_eq!(direct_dependency_version(&lock, "runtime", "nix"), "0.28.0");
}

#[test]
fn liquid_measurements_use_the_production_engine_and_optimized_profile() {
    let app: toml::Value = toml::from_str(include_str!("../../Cargo.toml")).unwrap();
    let probe: toml::Value =
        toml::from_str(include_str!("../../scripts/liquid-native-probe/Cargo.toml")).unwrap();
    let app_lock: toml::Value = toml::from_str(include_str!("../../Cargo.lock")).unwrap();
    let probe_lock: toml::Value =
        toml::from_str(include_str!("../../scripts/liquid-native-probe/Cargo.lock")).unwrap();
    for name in ["tokenizers", "nix", "sha2", "hex", "zstd"] {
        let version = |lock: &toml::Value, manifest: &toml::Value| {
            direct_dependency_version(lock, manifest["package"]["name"].as_str().unwrap(), name)
        };
        assert_eq!(
            version(&app_lock, &app),
            version(&probe_lock, &probe),
            "measurement runtime drifted: {name}"
        );
        let dependency = |manifest: &toml::Value| {
            manifest["dependencies"]
                .get(name)
                .or_else(|| {
                    manifest
                        .get("target")
                        .and_then(|target| target.get("cfg(unix)"))
                        .and_then(|target| target.get("dependencies"))
                        .and_then(|dependencies| dependencies.get(name))
                })
                .cloned()
                .expect("production runtime dependency")
        };
        assert_eq!(
            dependency(&app),
            dependency(&probe),
            "measurement dependency options drifted: {name}"
        );
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let patch = |manifest: &toml::Value, directory: &Path| {
        directory
            .join(
                manifest["patch"]["crates-io"]["tokenizers"]["path"]
                    .as_str()
                    .unwrap(),
            )
            .canonicalize()
            .unwrap()
    };
    assert_eq!(
        patch(&app, root),
        patch(&probe, &root.join("scripts/liquid-native-probe")),
        "measurement must use the same patched tokenizer implementation"
    );
    let task: toml::Value = toml::from_str(include_str!("../../xtask/Cargo.toml")).unwrap();
    assert_eq!(
        app["dependencies"]["sha2"], task["dependencies"]["sha2"],
        "package verification must use the same hardware hashing implementation"
    );
    assert_eq!(
        app["dependencies"]["hex"], task["dependencies"]["hex"],
        "package verification must use the same hash encoding implementation"
    );
    // sha2 0.11 selects accelerated hardware backends by default. Matching
    // dependency options keeps all three consumers on the same implementation.
    for manifest in [&app, &probe, &task] {
        assert_eq!(
            manifest["profile"]["dev"]["package"]["sha2"]["opt-level"].as_integer(),
            Some(3),
            "model verification must remain usable during cargo run"
        );
    }
    for setting in ["lto", "codegen-units", "strip"] {
        assert_eq!(
            app["profile"]["release"][setting], probe["profile"]["release"][setting],
            "unmatched optimized profile: {setting}"
        );
    }
}

#[test]
fn packaged_pdfium_matches_the_binding_and_threading_policy() {
    let cargo: toml::Value = toml::from_str(include_str!("../../Cargo.toml")).unwrap();
    let binding = &cargo["dependencies"]["pdfium-render"];
    assert_eq!(
        binding["version"].as_str().unwrap(),
        format!("={}", package_pins::PDFIUM_BINDING_VERSION)
    );
    assert_eq!(binding["default-features"].as_bool(), Some(false));
    let features = binding["features"].as_array().unwrap();
    for feature in [
        format!("pdfium_{}", package_pins::PDFIUM_VERSION),
        "thread_safe".into(),
    ] {
        assert!(
            features.iter().any(|v| v.as_str() == Some(&feature)),
            "missing {feature}"
        );
    }
}
