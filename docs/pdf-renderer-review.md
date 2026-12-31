# PDF renderer review

The [PDF Arena panorama](https://pdf-arena.com/panorama/) is a comparison
of PDF readers. Its [overview](https://pdf-arena.com/en/) separates
rendering, interactivity, stability, conformance and performance. The
[benchmark repository](https://github.com/devruso-php-caca/pdf-arena)
describes opening, random page navigation, CPU and memory measurements.
Its results do not measure Tiptoptyp's integration or macOS presentation.

Keep PDFium as the default. Tiptoptyp already uses its native library for
page rendering, text, links and navigation, with an existing packaged
macOS build and tests. A higher aggregate benchmark score alone does not
establish parity for these APIs or for the editor's incremental rendering.
The arena includes alternative engines worth evaluating on local TeX and
Typst output. A replacement would need a matched workload, API and license
review, and deployment checks on the supported architectures.
