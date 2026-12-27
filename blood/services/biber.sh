#!/bin/sh
# Older universal PAR launchers run /usr/bin/lipo -extract_family, an
# option newer Apple toolchains have dropped. Extract the same architecture
# inside this job. Biber's unpacked PAR cache can be reused between builds.
set -eu
bin=$1
program=$2
shift 2
if [ -f "$program" ] && /usr/bin/head -c 262144 "$program" | LC_ALL=C /usr/bin/grep -aFq -- '-extract_family'; then
    arch=$(/usr/bin/uname -m)
    case " $(/usr/bin/lipo -archs "$program" 2>/dev/null || true) " in
        " $arch ") ;;
        *" $arch "*)
            thin="$bin/native/biber"
            if [ ! -x "$thin" ]; then
                /bin/mkdir -p "$bin/native"
                /usr/bin/lipo "$program" -thin "$arch" -output "$thin.$$"
                /bin/mv -f "$thin.$$" "$thin"
            fi
            program=$thin
            ;;
    esac
fi
exec "$program" "$@"
