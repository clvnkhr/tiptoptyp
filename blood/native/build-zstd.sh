#!/bin/sh
# Compile the C library for one architecture without changing a host install.
set -eu
src=${1:?Pass the lib directory from the Zstandard source distribution}
dest=${2:?Pass an output prefix}
cpu=${3:?Pass arm64 or x86_64}
minimum=${4:?Pass the minimum macOS version}
test -f "$src/zstd.h"
mkdir -p "$dest/lib" "$dest/include"
objects=$(mktemp -d "$dest/objects.XXXXXXXX")
trap 'rm -rf "$objects"' EXIT
for unit in "$src"/common/*.c "$src"/compress/*.c "$src"/decompress/*.c; do
    xcrun clang -arch "$cpu" -mmacosx-version-min="$minimum" -O3 -DNDEBUG -DZSTD_DISABLE_ASM \
        -I"$src" -I"$src/common" -c "$unit" -o "$objects/$(basename "$unit").o"
done
xcrun libtool -static -o "$objects/libzstd.a" "$objects"/*.o
cp "$src/zstd.h" "$src/zstd_errors.h" "$dest/include/"
mv "$objects/libzstd.a" "$dest/lib/libzstd.a"
