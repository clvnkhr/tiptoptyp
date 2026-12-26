# tiptoptyp in Blood

This package builds a separate native editor for macOS. Blood owns the workspace, document history, input rules, menus, tool plans and admission of results. The Objective-C files in `native/` connect it to AppKit, WebKit, PDFium, system file coordination and subprocesses. The app does not load a tiptoptyp Rust library or launch the Rust editor.

## Build and run

Use Blood 0.0.19 on Apple Silicon, Xcode Command Line Tools and Homebrew LLVM. Install Blood on PATH or set `BLOOD` to its absolute path. The makefile also finds an installation in `.toolchain/bin` in this directory. The compiler wrapper selects Apple Clang for Objective-C and Homebrew Clang for Blood’s generated code.

```sh
cd blood
make dev
out/tiptoptyp-dev --check-runtime
out/tiptoptyp-dev --check-toolchain
out/tiptoptyp-dev ../manual-tests/typst-preview.typ
```

Use `make` for the optimized binary at `out/tiptoptyp`. Keep the binary in this checkout so it can find the existing templates, icons, Markdown preamble, scripts and fetched tools. The toolchain layout follows the [repository instructions](../README.md#prepare-tools-and-launch). The editor prefers the named `TIPTOPTYP_*` executable overrides, then `toolchain/bin`, then PATH. PDFium lives in `toolchain/pdfium-targets`.

Use a document path or a workspace folder, or launch without a path. Command-Shift-P opens Commands. Command-R compiles to a PDF beside the document. Automatic previews use private output. For a single compilation use `out/tiptoptyp-dev --compile input.typ new-output.pdf`. The command refuses to replace an existing file.

## Verify

```sh
make test
make dev
python3 tests/compile.py
python3 tests/desktop.py
```

The compiler checks use disposable projects and inspect extracted text when `pdftotext` is installed. The desktop checks use the repository’s Swift input driver. They require an unlocked Mac with Accessibility and input permission. Keep the fixture app in front while they run. The driver checks the foreground process before posting input. No desktop images are taken.

To inspect only the editor viewport, run from the repository root.

```sh
TIPTOPTYP_UI_TRACE=1 blood/out/tiptoptyp-dev --pdfium --ui-screenshot-exit docs/ui-snapshots/theme-fixture.typ
```

This writes a private PNG in `.tiptoptyp/screenshots/blood`. A viewport capture can omit WebKit’s native layers. Inspect the renderer report and native bounds separately.
