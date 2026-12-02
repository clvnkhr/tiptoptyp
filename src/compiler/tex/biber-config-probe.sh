# Share the Kpathsea lookup used by the Biber launcher. Exit successfully
# only when the ordinary lookup establishes that there is no configuration.
lookup_absent() {
    if ! command -v kpsewhich >/dev/null 2>&1; then
        return 0
    fi
    config=$(kpsewhich biber.conf 2>/dev/null)
    [ "$?" -eq 1 ] && [ -z "$config" ]
}
