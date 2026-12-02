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
marker=reused
if IFS= read -r parent 2>/dev/null < "$state/lookup-parent" &&
   [ "${PWD%/*}" = "$parent" ]; then
    # The lookup sibling is empty. With only flat bibliography inputs,
    # relative searches from either directory have the same result.
    marker=reused-with-lookup
    for input in ./* ./.[!.]* ./..?*; do
        [ -e "$input" ] || [ -L "$input" ] || continue
        case "$input" in
            ./*.bib|./*.bcf) [ -f "$input" ] && continue ;;
        esac
        marker=reused
        break
    done
fi
if [ "$marker" = reused ] && ! lookup_absent; then
    run_biber "$@"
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
       : > "$state/$marker"; then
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
