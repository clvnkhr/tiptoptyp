#!/bin/sh
# Audit app-owned code separately from Blood UI's platform implementation.
set -eu
cd "$(dirname "$0")/.."
if grep -En 'AppKit|Cocoa/|WebKit|PDFKit|NSApplication([^S]|$)|NSWindow|NSView|NSPasteboard|NSWorkspace|NSEvent|NSImage|NSTextView|WKWebView|NSOpenPanel|NSSavePanel|NSPrint' \
    ./*.blood native/*.m native/*.h native/*.sh; then
    printf '%s\n' 'Unexpected desktop API in app-owned code' >&2
    exit 1
fi
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
zstd=${ZSTD_PREFIX:-/opt/homebrew/opt/zstd}
for src in native/*.m; do
    xcrun clang -I"$zstd/include" -fobjc-arc -c "$src" -o "$tmp/$(basename "$src").o"
done
# A standalone link checks the imports of all app-owned translation units.
# Only the library wake-up function is provided by Blood UI at runtime.
cat > "$tmp/probe.c" <<'PROBE'
#include <stdint.h>
uint64_t blood_ui_post_event(uint64_t a, uint64_t b, uint64_t c, int64_t d, int64_t e) { return 0; }
int main(void) { return 0; }
PROBE
xcrun clang "$tmp"/*.o "$tmp/probe.c" "$zstd/lib/libzstd.a" -lcurl -framework Foundation -framework Accelerate -framework CoreGraphics -framework ImageIO -o "$tmp/probe"
if xcrun otool -L "$tmp/probe" | grep -E '/(AppKit|WebKit|Cocoa|PDFKit).framework'; then
    exit 1
fi
printf '%s\n' 'PASS app sources and standalone service link'
