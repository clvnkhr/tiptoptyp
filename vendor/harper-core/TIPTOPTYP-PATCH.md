# Local harper-core dependency patch

Source: crates.io harper-core 3.2.0.
Archive: https://crates.io/api/v1/crates/harper-core/3.2.0/download
Registry archive SHA-256: `e297ce4ebe1d64b3dc938cf02e7b6b692634c069dc4c67549941bd5cf7b85754`.
Upstream VCS commit: `ea9ab1b8f95be99a5d4040c53be92a6c2ad7f7f3`; path: `harper-core`.

Replace the unmaintained `paste` dependency with maintained `pastey` 0.2.3, updating the actual dependency name and Rust import paths. The macro remains named `paste!`, as provided by pastey. There is no compatibility alias. Beyond upstream 3.2.0's changes, runtime APIs, grammar rules, numerical kernels and tokenization behavior are unchanged by this dependency patch.

Zip is upgraded from 8.6.0 to 9.1.2, fixing RUSTSEC-2026-0367, RUSTSEC-2026-0368 and RUSTSEC-2026-0369. Its filename API now returns a Result; the in-memory Weirpack reader handles it with `?`. Unicode and legacy CP437 filenames remain covered. Archive extraction is not introduced.

Both normalized and original manifests are kept consistent. Published source, resources, tests and license files are retained. Upstream package lockfiles are omitted: these library patches are resolved by the app's root Cargo.lock. The VCS receipt is retained unchanged.

Validation targets: the app's default workspace tests compile and exercise the patched consumers. Root integration tests in `tests/contracts/harper_archive.rs` cover Unicode Weirpack round trips, dictionary metadata and legacy CP437 filenames for the Zip API adjustment. These tests run in normal CI without requiring upstream package dev-dependency graphs. The dependency policy must pass with no new advisory exceptions.

License: Apache-2.0. The published crate declares this license but omits its text; LICENSE is verified against the upstream repository at the recorded VCS commit: https://raw.githubusercontent.com/Automattic/harper/ea9ab1b8f95be99a5d4040c53be92a6c2ad7f7f3/LICENSE.
