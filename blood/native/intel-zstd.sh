#!/bin/sh
# Compile the C library for the Intel slice without changing a host install.
set -eu
src=${1:?Pass the lib directory from the Zstandard source distribution}
dest=${2:?Pass an output prefix}
test -f "$src/zstd.h"
mkdir -p "$dest/lib" "$dest/include"
cp "$src/zstd.h" "$src/zstd_errors.h" "$dest/include/"
objects=$(mktemp -d "$dest/objects.XXXXXXXX")
trap 'rm -rf "$objects"' EXIT
for unit in "$src"/common/*.c "$src"/compress/*.c "$src"/decompress/*.c; do
    xcrun clang -arch x86_64 -mmacosx-version-min=15.0 -O3 -DNDEBUG -DZSTD_DISABLE_ASM \
        -I"$src" -I"$src/common" -c "$unit" -o "$objects/$(basename "$unit").o"
done
xcrun libtool -static -o "$objects/libzstd.a" "$objects"/*.o
mv "$objects/libzstd.a" "$dest/lib/libzstd.a"
