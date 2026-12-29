#!/bin/sh
set -eu
# Compile C and Objective-C with the SDK's matching compiler and link Blood's
# generated code with LLVM. Newer upstream Clang emits class-message stubs
# that older Apple linkers do not understand.
zstd=${ZSTD_PREFIX:-/opt/homebrew/opt/zstd}
for arg do
    case "$arg" in
        *.m|*.c) exec xcrun clang -Werror=unguarded-availability -I"$zstd/include" "$@" ;;
    esac
done
# Keep the standalone application independent of the local Homebrew prefix.
for arg do
    shift
    if [ "$arg" = "-lzstd" ]; then arg="$zstd/lib/libzstd.a"; fi
    set -- "$@" "$arg"
done
exec "${TIPTOPTYP_LLVM_CLANG:-/opt/homebrew/opt/llvm/bin/clang}" -isysroot "$(xcrun --sdk macosx --show-sdk-path)" "$@"
