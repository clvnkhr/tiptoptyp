#!/bin/sh
set -eu
# Compile C and Objective-C with the SDK's matching compiler and link Blood's
# generated code with LLVM. Newer upstream Clang emits class-message stubs
# that older Apple linkers do not understand.
for arg do
    case "$arg" in
        *.m|*.c) exec xcrun clang "$@" ;;
    esac
done
exec "${TIPTOPTYP_LLVM_CLANG:-/opt/homebrew/opt/llvm/bin/clang}" -isysroot "$(xcrun --sdk macosx --show-sdk-path)" "$@"
