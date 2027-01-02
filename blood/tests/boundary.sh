#!/bin/sh
# Audit app-owned code separately from Blood UI's platform implementation.
set -eu
cd "$(dirname "$0")/.."
# The dedicated Overleaf adapter embeds one browser in a Blood window.
# Keep the print API check active even in that adapter.
if ! awk '
    {
        line=$0
        if (FILENAME=="native/webkit.m") {
            gsub(/WebKit|WKWebView|NSViewWidthSizable|NSViewHeightSizable/,"")
            if (/blood_mac_nswindow\(/) gsub(/NSWindow/,"")
        }
        if (FILENAME=="native/host.m" || FILENAME=="native/host.h") gsub(/TTWebKit\(/,"")
        if (FILENAME=="./package.blood" && /frameworks:/) sub(/"WebKit"/,"")
        if (FILENAME ~ /^\.\/overleaf_.*\.blood$/) gsub(/WebKit (window|profile)/,"")
        if (/AppKit|Cocoa\/|WebKit|PDFKit|NSApplication([^S]|$)|NSWindow|NSView|NSPasteboard|NSWorkspace|NSEvent|NSImage|NSTextView|WKWebView|NSOpenPanel|NSSavePanel|NSPrint/) {
            print FILENAME ":" FNR ":" line
            failed=1
        }
    }
    END { exit failed }
' ./*.blood native/*.m native/*.h native/*.sh native/*.swift; then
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
# Stub the Blood host entry points, including the Overleaf window handle.
xcrun clang -fobjc-arc "$tmp"/*.o tests/appearance_watch.m "$zstd/lib/libzstd.a" -lcurl -liconv -licucore -framework Foundation -framework WebKit -framework Metal -framework Accelerate -framework CoreGraphics -framework ImageIO -framework CoreText -framework CoreServices -o "$tmp/probe"
if xcrun otool -L "$tmp/probe" | grep -E '/(AppKit|Cocoa|PDFKit).framework'; then
    exit 1
fi
"$tmp/probe"
printf '%s\n' 'PASS app sources and standalone service link'
