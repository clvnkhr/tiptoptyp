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
zstd=$(python3 -B deployment.py --zstd arm64)
export MACOSX_DEPLOYMENT_TARGET=$(cat native/macos.version)
python3 -B patches/workspace.py
for src in native/*.m; do
    xcrun clang -Werror=unguarded-availability -I"$zstd/include" -Iout/mac-ui/app/native -fobjc-arc -c "$src" -o "$tmp/$(basename "$src").o"
done
# A standalone link checks the imports of all app-owned translation units.
# Only the UI wake-up, image and final render hooks need stand-ins here.
xcrun clang -fobjc-arc "$tmp"/*.o tests/appearance_watch.m "$zstd/lib/libzstd.a" -lcurl -liconv -licucore -framework Foundation -framework Metal -framework Accelerate -framework CoreGraphics -framework ImageIO -framework CoreText -framework CoreServices -o "$tmp/probe"
if xcrun otool -L "$tmp/probe" | grep -E '/(AppKit|WebKit|Cocoa|PDFKit).framework'; then
    exit 1
fi
"$tmp/probe"
printf '%s\n' 'PASS app sources and standalone service link'
