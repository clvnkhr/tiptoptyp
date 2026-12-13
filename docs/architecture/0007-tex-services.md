# Native TeX services

Status: implemented, 22 September 2026.

The app owns compilation, editor intelligence, formatting and linting separately.
These are per-window services, with exact document keys and bounded queues. They
never route native TeX through Typst, miTeX or Tinymist's preview protocol.

| Feature | Default | Alternatives / independent controls |
| --- | --- | --- |
| Build | Tectonic | Disable builds; installed pdfLaTeX, XeLaTeX or LuaLaTeX |
| Editor intelligence | TexLab | Disable the service, completion, hover, or its diagnostics separately |
| Formatting | Badness | tex-fmt or disabled; only one formatter at a time |
| Linting | Badness | Independently enabled, even with TexLab or formatting disabled |

All four executables use the existing pinned sidecar/custom-path resolution.
Discovery happens at startup or explicit settings refresh, never during paint.
Missing tools report the affected feature without silently selecting another
provider. Packaging records release URLs and hashes. Tectonic has no native
Windows ARM release: that target uses its official Windows x64 executable.

## Builds and publication

The shared TeX finite-build adapter owns a private source mirror and output directory
below the project's `.tiptoptyp`, along with the child process and its logs.
The entry buffer and dirty open TeX buffers overlay their on-disk sources in the
private mirror; other included files remain disk-backed. Relative paths retain project layout. Build
outputs must never overwrite the user's PDF, source or auxiliary files.
Tectonic drives its own TeX and BibTeX passes and invokes the selected external
Biber when BibLaTeX requests it. If Biber needs a different control-file version,
the adapter can use the matching BibLaTeX files from Biber's TeX Live installation.
It places those files in the private mirror, gives project-local files precedence,
and honors an explicit Tectonic `--bundle` or `--format` choice. The compiler
stays Tectonic through every pass. If the adapter cannot find a matching pair,
Problems reports the versions and the Biber settings location.

System pdfLaTeX, XeLaTeX and LuaLaTeX engines default to finite latexmk builds.
Latexmk chooses BibTeX or Biber from the generated auxiliary files and reruns the
selected engine until references settle. Direct mode runs two or three basic TeX
passes. The editable `-bibtex-cond` default preserves a supplied `.bbl` when its
source `.bib` is unavailable. The app owns watching, cancellation, source overlays
and private output paths. Active TeX builds exclude Biber cache reset across editor
windows. Reset removes only the verified Biber PAR cache leaf.
Shell escape is disabled. Package downloads are allowed by default, with an
independent cached-packages-only setting. Private outputs live until the build
session is retired, and canonical PDF bytes are snapshotted before cleanup.

Edits replace queued builds. Switching engines, roots or settings retires the
previous child. Failed or cancelled builds cannot publish an earlier PDF.
The existing compiler publication, artifact-generation and PDFium paths remain
responsible for preview/export. Installed system engines are resolved on PATH or
at MacTeX's stable `/Library/TeX/texbin` link. Settings paint reads that cached
resolution; refreshing tools updates it.

All engines request SyncTeX output. Its bounded map is retained alongside the PDF
before retiring the private directory. One coalescing background job invokes the
installed `synctex` utility (also detected at the MacTeX link), with a ten-second
and one-MiB output limit. Forward and inverse results are admitted only for the
same PDF generation and preview path. Mirrored input paths map back to real files.
Navigation does not rebuild a document. The utility is not bundled: Tectonic
users also need an installed SyncTeX command for source/PDF navigation.

## Editor services

TexLab supplies completion, hover and editor diagnostics. Its automatic build,
external viewer, ChkTeX and formatter are disabled: the app owns those roles.
Badness runs in LSP mode for versioned diagnostics and formatting. If neither
Badness feature is enabled, its process is stopped. tex-fmt is invoked with
stdin/stdout only for an explicit formatting request; it never edits files.

A concrete TeX coordinator owns these processes. It shares bounded JSON-RPC
framing and standard feature codecs with Tinymist, without a plugin registry.
Every request/result carries the settings generation and document key. Source
changes are coalesced, document switches send close/open, and replies from
previous documents, versions or providers cannot edit the active buffer.
Formatting uses the existing atomic edit/undo and protected save workflow.
Settings changes retire the previous generation and clear its diagnostics;
enabled providers republish fresh reports. UTF-16 LSP positions are converted against the exact source before UI publication.

TexLab receives a private projection of balanced label and reference arguments
whose punctuation would otherwise split the key in its parser. Substitutions
preserve UTF-16 positions and are reversed in replies. Disk files, editor text
and other providers use the original source. For a protected key that may
resolve in an unopened file, the TeX compiler owns the missing-reference check.

## Validation contract

Test defaults, independent toggles, routing, private output paths, cancellation,
missing tools, Unicode diagnostics, malformed/stale replies and one-transaction
formatting. Exercise the pinned real tools against private fixtures, including
TeX error/recovery and Typst regression builds. Preserve source/PDF fixtures.
Run the repository's required checks. No full theme-gallery recapture is needed
for service behavior; settings controls receive semantic coverage.

## Upstream contracts

- [Tectonic compile options](https://github.com/tectonic-typesetting/tectonic/blob/master/src/bin/tectonic/compile.rs)
- [TexLab configuration](https://github.com/latex-lsp/texlab/wiki/Configuration)
- [Badness editor setup](https://badness.dev/guide/editor-setup.html)
- [tex-fmt CLI](https://github.com/WGUNDERWOOD/tex-fmt)

## Concrete limits

### TeX magic comments

TeX builds recognize case and spacing variants of the conventional header
directives, including `%!TEX program=xelatex`. Header scanning stops at the
first TeX code line, 256 lines or 64 KiB. The conventions follow the official
[TeXstudio header reference](https://texstudio-org.github.io/advanced.html#advanced-header-usage)
and [TeXShop's program/BIB directives](https://pages.uoregon.edu/koch/texshop/changes_3.html).

| Header | Effect in tiptoptyp |
| --- | --- |
| `% !TeX root = ../main.tex` | Compile the root document, resolving each relative path from the declaring file. Chains are bounded and cycles/missing files are errors. Root files must stay inside the workspace. |
| `% !TeX program = xelatex` | Choose `tectonic`, `pdflatex`, `xelatex` or `lualatex` for this build. `TS-program` is supported; known `latexmk` engine names select the corresponding finite driver. |
| `% !BIB program = biber` | Select the bibliography tool for system latexmk builds and require Biber availability for Tectonic. Use `backend=biber` in BibLaTeX to request Biber during a Tectonic build. |
| `% !TeX encoding = UTF-8` | Validate the UTF-8 declaration. Legacy encodings require explicit encoding import and updating the declaration; comments do not silently transcode source or saved files. |
| `% !TeX spellcheck = en_GB` | Select the local writing language; underscore and hyphen locale forms are accepted. `none` disables Harper and LTeX+ for this TeX document, preserving Unicode and compiler checks. LTeX+'s explicit language override still wins when following document language is disabled. |

The selected preview document starts root resolution; another active tab cannot
redirect that preview. The final root's build directives override global build
defaults without changing Settings. Dirty open TeX buffers are overlaid inside
the private build mirror. Automatic Compile PDF output follows the resolved root
name; explicitly chosen Export destinations are retained. The LaTeXdiff wizard
compiles its generated file with the selected compiler, independent of inherited
root comments.

Document headers cannot launch arbitrary scripts, commands or command-line
options. Known unsupported executable directives produce an actionable build
error. Ordinary editor-only metadata is ignored. See
[TeX magic snippets](../tex-completion.md#tex-magic-comment-snippets) for insertion
and the targeted action for adding missing presets to an existing snippet library.

### Other service limits

This implements the editor's existing completion, hover and diagnostic surfaces.
It does not claim every LSP method. The preview-entry selector chooses the initial
document; TeX builds resolve its magic-comment root chain and use unsaved open TeX
buffers as private overlays. Saves and explicit builds trigger a refresh;
external dependency watching remains future work. Build diagnostics retain
raw output, and known fatal wrapper messages become details of the located error.
TexLab can publish unversioned diagnostics under LSP; those are accepted only for
the current URI/session. Edits retain stale annotations until their replacements
arrive. Versioned diagnostics reject older
versions. Every formatting/completion/hover response has an exact request key.

The pinned real sidecars are Tectonic 0.17.0, TexLab 5.26.0, Badness 0.29.0 and
tex-fmt 0.5.7. Archives are verified against the hashes published in official
release metadata. `toolchain/tex-licenses.tsv` records each upstream license URL
and hash; packaging verifies and includes them alongside binary provenance.

Only macOS arm64 runtime behavior has been exercised here. Windows and Linux
have pinned release mappings and portable Rust implementations; this is not a
claim of native GUI or runtime validation on those platforms. Unix cancellation
kills the process group, including custom wrappers. Windows currently reaps the
direct tool process; these adapters disable external builds/viewers/shell escape,
but custom wrappers that spawn descendants need a future Windows job-object owner.


## Regression and runtime evidence

The deterministic suite covers independent controls, native TeX/Typst preview
selection, UTF-16 locations (including split-surrogate rejection), preservation
of all diagnostic providers in mixed tabs, exact reply admission, one-transaction
formatting/undo, private output cleanup, cancellation and dotted entry names.
Build request generations also reject old engine/root results at the same editor
revision. Location conversion sorts requested positions then walks source once;
no whole-document index is rebuilt per diagnostic. Ordinary Typst documents do
not start the TeX coordinator, and a stopped coordinator blocks on its queue.

Real macOS arm64 sidecar tests exercise TexLab command completion and hover,
Badness lint publication and formatting, and tex-fmt formatting while leaving the
source file untouched. Tectonic builds unsaved source with a relative `\input`,
reports a located undefined-command error, recovers, and cleans its private
workspace. First-use downloads hit upstream timeouts during cache warmup; a
subsequent run completed. Replacement and shutdown remain cancellable during
network work, and a stalled build has a ten-minute ceiling.

The settings controls are covered with semantic egui tests. No screenshots were
retaken, and this work does not claim fresh framebuffer/native composition QA.
Local logs, binary hashes and matched optimized Typst measurements are retained
in `.tiptoptyp/tex-services-evidence/` (ignored runtime evidence).

Required checks pass: formatting, strict all-target Clippy, 1,198 tests (23 opt-in
tests excluded from the normal suite), and all 14 xtask tests. The exact real-tool
probes also pass. The ongoing edits to `todo.typ` in master are kept separate
from this integration; the standard LaTeX follow-up is recorded above.

The matched optimized Typst success/error/recovery cycle measured a median of
1.050 s before and 1.041 s after (-0.8%). Each stage used one
warmup and five samples with Rust 1.98.1, Typst 0.15.1 and the same fixture on
macOS 14.6.1 arm64. This is a headless compiler-worker observation, not a GUI or
cross-platform performance guarantee. No material Typst performance regression
was observed. New TeX services have no pre-existing runtime baseline.


## 2026-09-25 system-engine and SyncTeX coverage

The opt-in `installed_engines_build_and_synctex_round_trip_after_private_mirror_is_removed`
test compiles unsaved source with all three installed system engines, removes the
private build mirror, and checks both directions of navigation. The Tectonic
build/error/recovery test now also resolves a location from its emitted SyncTeX map.
These checks passed with the installed macOS arm64 tools. No system-engine
bibliography support or other-platform runtime coverage is claimed.
