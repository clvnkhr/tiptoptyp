# App-generated values precede this script.
# This runs in the private directory Tectonic actually gives Biber.
# PAR's bootstrap searches PATH for its own archive. Restore the tool path
# that Tectonic would have given the real executable without the launcher.
export PATH="${PATH#"$state:"}"

run_biber() {
    if [ "$reuse_only" = true ]; then
        printf '%s\n' 'Biber needs to run for the current bibliography inputs.' >&2
        exit 1
    fi
    exec "$program" "$@"
}

if [ "$#" -ne 1 ] || [ "$1" != "$job" ] ||
   [ ! -f "./$job.bcf" ] ||
   [ -e "./$job.bbl" ] || [ -e "./$job.blg" ]; then
    run_biber "$@"
fi

# Biber's default config discovery can change its inputs and output.
# Leave those invocations, and Perl runtime overrides, to Biber.
if [ -f biber.conf ] || [ -f .biber.conf ] ||
   [ -f "${HOME:-.}/.biber.conf" ] ||
   [ -f "${HOME:-.}/.config/biber/biber.conf" ] ||
   [ -f "${HOME:-.}/Library/biber/biber.conf" ] ||
   [ -f "${XDG_CONFIG_HOME:-.}/biber/biber.conf" ] ||
   [ -n "${PERL5OPT:-}${PERL5LIB:-}${PERLLIB:-}${ISBN_RANGE_MESSAGE:-}" ]; then
    run_biber "$@"
fi
if command -v kpsewhich >/dev/null 2>&1; then
    config=$(kpsewhich biber.conf 2>/dev/null)
    if [ "$?" -ne 1 ] || [ -n "$config" ]; then
        run_biber "$@"
    fi
fi

reuse=false
if /usr/bin/cmp -s "$state/seed/control" "./$job.bcf"; then
    reuse=true
    for input in "$state"/seed/data/*; do
        current="./${input##*/}"
        if [ ! -f "$current" ] || ! /usr/bin/cmp -s "$input" "$current"; then
            reuse=false
            break
        fi
    done
fi
if [ "$reuse" = true ]; then
    if /bin/cp "$state/seed/output.bbl" "./$job.bbl" &&
       /bin/cp "$state/seed/output.blg" "./$job.blg" &&
       : > "$state/reused"; then
        exit 0
    fi
    /bin/rm -f "./$job.bbl" "./$job.blg"
fi
if [ "$reuse_only" = true ]; then
    run_biber "$@"
fi

# Capture the actual control and data handed to Biber. TeX's subsequent
# passes can rewrite the control file. Count and size limits bound recording.
record() {
    /bin/mkdir -p "$state/capture/data" || return 1
    remaining=4194304
    count=0
    for input in "./$job.bcf" ./*.bib; do
        [ -f "$input" ] || return 1
        count=$((count + 1))
        [ "$count" -le 33 ] || return 1
        case "$input" in
            "./$job.bcf") saved="$state/capture/control" ;;
            *) saved="$state/capture/data/${input##*/}" ;;
        esac
        /usr/bin/head -c "$((remaining + 1))" "$input" > "$saved" || return 1
        size=$(/usr/bin/wc -c < "$saved") || return 1
        [ "$size" -le "$remaining" ] || return 1
        remaining=$((remaining - size))
    done
}

if ! record; then
    exec "$program" "$@"
fi
"$program" "$@" || exit "$?"
if [ -s "./$job.bbl" ] && [ -s "./$job.blg" ]; then
    /usr/bin/head -c 4194305 "./$job.bbl" > "$state/capture/output.bbl" &&
    /usr/bin/head -c 4194305 "./$job.blg" > "$state/capture/output.blg" &&
    : > "$state/recorded"
fi
exit 0
