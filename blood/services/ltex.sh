#!/bin/sh
# Default startup uses the two pinned archives in toolchain/ltex. Explicit
# repairs hand a verified candidate back to the owning window for activation.
set -eu
umask 077
PATH=/usr/bin:/bin:/opt/homebrew/bin:/usr/local/bin
export PATH
unset CDPATH JAVA_HOME JAVACMD JAVA_TOOL_OPTIONS JDK_JAVA_OPTIONS _JAVA_OPTIONS CLASSPATH CLASSPATH_PREFIX
mode=${1-}
case "$mode" in prepare|serve|restore|redownload) ;; *) exit 2 ;; esac
here=$(cd -P "$(dirname "$0")/.." && pwd)
out=${TIPTOPTYP_LTEX_HOME:-$here/out}
case "$out" in /|*'/../'*|*/..) exit 2 ;; /*) ;; *) exit 2 ;; esac
assets=$here/../toolchain/ltex
cpu=${TIPTOPTYP_LTEX_ARCH:-$(uname -m)}
jdk=jdk-25.0.5.1+2
shared=33f1e5306a2393b780786437e398682e8de001171cb074cdd68da028be3ac88b
runtime=5a0a3b1c439897e66d0d5cba8924a8ce542d21ab6fcba78e513916d3ccaeb4f7
case "$cpu" in
    arm64) ;;
    x86_64) runtime=fac7e81bba96b45cfc3381dbc8bbca6ffd129e3e30aed70493245b61dde7d639 ;;
    *) echo "Unsupported Java architecture." >&2; exit 1 ;;
esac
stamp=$out/ltex-19-$cpu.ready
home=
if [ -f "$stamp" ]; then
    read -r name < "$stamp" || name=
    case "$name" in
        ltex.[a-zA-Z0-9][a-zA-Z0-9][a-zA-Z0-9][a-zA-Z0-9][a-zA-Z0-9][a-zA-Z0-9][a-zA-Z0-9][a-zA-Z0-9]) home=$out/$name ;;
    esac
fi
complete() {
    [ -n "$home" ] && [ ! -L "$home" ] && [ -x "$home/$jdk/bin/java" ] && [ -x "$home/bin/ltex-ls-plus" ] &&
        [ -f "$home/$jdk/lib/server/libjvm.dylib" ] && [ -d "$home/lib" ] &&
        [ -f "$home/digest" ] && [ "$(cat "$home/digest")" = "$shared$runtime" ]
}
fetch() {
    /usr/bin/curl --disable --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
        --connect-timeout 15 --max-time 300 --max-filesize "$2" --output "$1" "$4"
    test "$(wc -c < "$1")" -eq "$2" || { echo "Incomplete LTeX+ download." >&2; exit 1; }
    printf '%s  %s\n' "$3" "$1" | shasum -a 256 -c - >/dev/null
}
stage() {
    if [ "$mode" = redownload ]; then
        # Upstream release digests and lengths match toolchain/ltex/PROVENANCE.json.
        fetch common 266848008 02755a7ec52a1287df605a7cbb479a5561ef96a89020e51b5a1e6cb24171d6de \
            'https://github.com/ltex-plus/ltex-ls-plus/releases/download/19.0.0/ltex-ls-plus-19.0.0.tar.gz'
        if [ "$cpu" = x86_64 ]; then
            fetch runtime 42215950 "$runtime" \
                'https://github.com/adoptium/temurin25-binaries/releases/download/jdk-25.0.5.1%2B2/OpenJDK25U-jre_x64_mac_hotspot_25.0.5.1_2.tar.gz'
        else
            fetch runtime 56303568 70adbb3ce5cf924c8b60dd84272fdd5fba6d021014aa0c1f5cf66a198bd270c5 \
                'https://github.com/adoptium/temurin25-binaries/releases/download/jdk-25.0.5.1%2B2/OpenJDK25U-jre_aarch64_mac_hotspot_25.0.5.1_2.tar.gz'
        fi
        tar -xf common --strip-components 1
    else
        cp "$assets/shared.tar.zst" common
        if [ "$cpu" = x86_64 ]; then
            cp "$assets/../cache/OpenJDK25U-jre_x64_mac_hotspot_25.0.5.1_2.tar.gz" runtime
        else
            cp "$assets/aarch64-apple-darwin.tar.zst" runtime
        fi
        printf '%s  common\n%s  runtime\n' "$shared" "$runtime" | shasum -a 256 -c - >/dev/null
        tar -xf common
    fi
    if [ "$mode" = redownload ] || [ "$cpu" = x86_64 ]; then
        mkdir "$jdk"
        tar -xf runtime -C "$jdk" --strip-components 3 "$jdk-jre/Contents/Home"
    else
        tar -xf runtime
    fi
    rm common runtime
    printf '%s\n' "$shared$runtime" > digest
}
if ! complete || [ "$mode" = restore ] || [ "$mode" = redownload ]; then
    previous=
    if complete; then previous=$home; fi
    mkdir -p "$out"
    home=$(mktemp -d "$out/ltex.XXXXXXXX")
    discard() { if [ -n "$home" ] && [ -d "$home" ]; then rm -rf -- "$home"; fi; }
    trap discard EXIT
    trap 'exit 1' INT TERM HUP
    (cd "$home"; stage)
    complete || { echo "Incomplete LTeX+ installation." >&2; exit 1; }
    if [ "$mode" = restore ] || [ "$mode" = redownload ]; then
        if [ -n "$previous" ] && diff -qr "$home" "$previous" >/dev/null; then
            basename "$previous"
            exit 0
        fi
        basename "$home"
        trap - EXIT INT TERM HUP
        exit 0
    fi
    basename "$home" > "$home/ready"
    mv -f "$home/ready" "$stamp"
    trap - EXIT INT TERM HUP
fi
if [ "$mode" = prepare ]; then printf '%s\n' "$home"; exit 0; fi
shift
JAVA_HOME=$home/$jdk
JAVACMD=$JAVA_HOME/bin/java
# Only the bundled 19.0.0 launcher gets the two lazy detector classes.
# Repairs keep using the original archives. A missing or damaged overlay
# leaves the original server usable, including in an older preview.
overlay=$here/services/ltex-lazy-19.0.0.jar
overlay_sha=8025c59f69c3f64a17ed96b8aed083a351aeaed2d03544fb239042dbdfec51af
if [ -f "$home/lib/ltexls-plus-19.0.0.jar" ] && [ -f "$overlay" ] &&
    [ "$(shasum -a 256 < "$overlay" | awk '{print $1}')" = "$overlay_sha" ]; then
    export CLASSPATH_PREFIX="$overlay"
fi
JAVA_OPTS=${TIPTOPTYP_LTEX_HEAP:--Xms64m -Xmx640m -XX:MinHeapFreeRatio=10 -XX:MaxHeapFreeRatio=20 -XX:+ExitOnOutOfMemoryError}
export JAVA_HOME JAVACMD JAVA_OPTS
exec "$home/bin/ltex-ls-plus" "$@"
