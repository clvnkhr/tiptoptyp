#!/bin/sh
set -eu
# Compile C and Objective-C with the SDK's matching compiler and link Blood's
# generated code with LLVM. Newer upstream Clang emits class-message stubs
# that older Apple linkers do not understand.
zstd=${ZSTD_PREFIX:-/opt/homebrew/opt/zstd}
apple=${TTT_APPLE_DIR:-}
for arg do
    case "$arg" in
        *native/host.m) if [ -n "$apple" ]; then set -- -I"$apple" -DTTT_APPLE_MODEL=1 "$@"; fi; break ;;
    esac
done
for arg do
    case "$arg" in
        *.m|*.c) exec xcrun clang -Werror=unguarded-availability -I"$zstd/include" "$@" ;;
    esac
done
# Keep the standalone application independent of the local Homebrew prefix.
link=no
for arg do
    shift
    if [ "$arg" = "-lzstd" ]; then arg="$zstd/lib/libzstd.a"; link=yes; fi
    set -- "$@" "$arg"
done
sdk=$(xcrun --sdk macosx --show-sdk-path)
if [ "$link" = yes ] && [ -n "$apple" ]; then
    swift=$(dirname "$(xcrun --find swiftc)")/../lib/swift/macosx
    set -- "$@" "$apple/AppleModel.o" -L"$swift" -L"$sdk/usr/lib/swift"
fi
exec "${TIPTOPTYP_LLVM_CLANG:-/opt/homebrew/opt/llvm/bin/clang}" -isysroot "$sdk" "$@"
