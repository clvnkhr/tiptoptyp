# MacTeX's PAR bootstrap can call lipo -extract_family, which recent
# Apple tools reject. Try the installed program first, including its cache.
export PATH="${program%/*}:${PATH#"$bin:"}"
state=$(/usr/bin/mktemp -d "$bin/run.XXXXXXXX") || exec "$program" "$@"
"$program" "$@" 2>"$state/stderr"
status=$?
if [ "$status" -eq 255 ] &&
   /usr/bin/grep -Eq '(^|/)biber: extracting (arm64|x86_64) binary with lipo failed ' "$state/stderr" &&
   "$lipo" "$program" -thin "$(/usr/bin/uname -m)" -output "$state/biber"; then
    export PATH="$state:$PATH"
    exec "$state/biber" "$@"
fi
/bin/cat "$state/stderr" >&2
exit "$status"
