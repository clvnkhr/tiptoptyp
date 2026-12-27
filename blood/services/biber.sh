#!/bin/sh
# Preserve the configured executable, its arguments and PAR cache. Only a
# universal MacTeX Biber can need a second attempt with the native slice.
bin=$1
program=$2
shift 2
case "$program" in
    /*/biber|/biber) ;;
    *) exec "$program" "$@" ;;
esac
if [ ! -f "$program" ] || [ ! -x "$program" ]; then
    exec "$program" "$@"
fi
case "$(/usr/bin/od -An -tx1 -N4 "$program" | /usr/bin/tr -d ' \n')" in
    cafebabe|cafebabf) ;;
    *) exec "$program" "$@" ;;
esac

# PAR finds itself on PATH. Avoid delegating to the generated adapter again.
export PATH="${program%/*}:${PATH#"$bin:"}"
run=$(/usr/bin/mktemp -d "$bin/run.XXXXXXXX") || exec "$program" "$@"
"$program" "$@" 2>"$run/stderr"
status=$?
if [ "$status" -eq 255 ] &&
   /usr/bin/grep -Eq '(^|/)biber: extracting (arm64|x86_64) binary with lipo failed ' "$run/stderr" &&
   /usr/bin/lipo "$program" -thin "$(/usr/bin/uname -m)" -output "$run/biber"; then
    export PATH="$run:$PATH"
    exec "$run/biber" "$@"
fi
/bin/cat "$run/stderr" >&2
exit "$status"
