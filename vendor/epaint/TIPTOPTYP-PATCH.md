# Local epaint patch

The base library is the crates.io release of epaint 0.36.2, used under MIT.
The tarball SHA-256 is `a0ec0308dc23130fc1a7d4623a8534c2ed069c6dc84e258ee4f3de99615aa1a3`.
The manifest omits standalone benchmarks and development dependencies.

In upstream egui, every viewport pass advances the same text layout cache.
A paint of a small deferred child therefore evicts all the parent's paragraphs.
`src/text/fonts.rs` allows the application to select a generation per viewport.
`Fonts::begin_pass` finishes garbage collection for the previous viewport.
Before any widgets lay out, tiptoptyp selects the incoming cache and drops
departed viewports. Atlas replacement drops every generation together. The
selector assumes unnested passes, as used by tiptoptyp's native windows.

See `src/viewport_fonts.rs` and `src/app/editor_frame_tests.rs` in tiptoptyp
for lifecycle, font replacement and incremental paragraph reuse tests.

`LayoutHandle` is a weak reference plus the cache key already calculated
at layout time. When the app submits identical immutable inputs, the handle
skips rehashing their text and styles. It must match the current cache entry
by identity and pixel density. As for a normal cache hit, unchanged paragraphs
stay available for the next actual edit. Handles do not hold layouts alive.
