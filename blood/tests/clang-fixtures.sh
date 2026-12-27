#!/bin/sh
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
for arg do
    case "$arg" in
        *https.m) exec xcrun clang -DTTT_CITATION_FIXTURE=1 "$@" ;;
        *github.m) exec xcrun clang -DTTT_GITHUB_FIXTURE=1 "$@" ;;
    esac
done
exec "$here/../native/clang.sh" "$@"
