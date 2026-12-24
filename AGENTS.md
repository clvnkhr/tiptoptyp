# Working in tiptoptyp

Preserve unrelated edits, secrets and open work. Commit coherent changes and
push verified checkpoints to the tracking branch. Remove obsolete behavior
and names unless the user requests migration support. Preserve existing
persistence contracts outside the requested change.

## Required checks before handoff

- Reproduce regressions first. Choose focused tests from
  [the local test guide](docs/test-feedback-loop.md) while iterating.
  Run `sh scripts/check-local.sh all` before handoff.
- For [native interactions](docs/desktop-ui-journeys.md), run the affected
  journeys and report their outcomes separately. Check the actual build and
  renderer. Preparation, observation and missing permissions do not count
  as interaction coverage. Report blocked commands and missing capabilities.
- Test layout, routing and state transitions with pure functions or
  `egui_kittest`. When correctness depends on pixels, inspect fresh
  [viewport captures](docs/ui-qa-screenshots.md) in `.tiptoptyp/screenshots`.
  Never capture the desktop. For maintained visual contracts or changes to
  capture machinery, run `scripts/capture-theme-gallery.sh`.
- For native placement changes, retain `ui.preview.bounds` from
  `TIPTOPTYP_UI_TRACE=1`. Viewport images omit native siblings. Report any
  unverified composition and prefer repeated transitions over a settled frame.

## Design

- Give mutually exclusive phases their own data, request identity and
  cancellation handle. Keep independent preferences, retained results and
  concurrent jobs separate. Admit replies against the exact owner before
  consuming work. Test cancellation, stale and repeated events, owner
  departure and recovery. Update the [lifecycle map](docs/state-machines.md).

## Performance working agreement

- Keep tracing opt-in, bounded and free of document contents. Avoid idle
  polling, per-frame I/O and duplicate work. Keep automatic macOS Cargo
  cache cleanup enabled.
- For performance work, [measure](docs/performance.md) matched optimized
  workloads, record the environment and limitations, and test work bounds.
  When changing instrumentation, also run
  `cargo clippy --locked --all-targets --features profiling -- -D warnings`
  and `cargo test --locked --features profiling --no-fail-fast`.
