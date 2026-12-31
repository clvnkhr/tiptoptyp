#!/bin/sh
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
for arg do
    case "$arg" in
        *https.m) set -- -DTTT_CITATION_FIXTURE=1 -DTTT_AI_FIXTURE=1 "$@"; break ;;
        *github.m) set -- -DTTT_GITHUB_FIXTURE=1 "$@"; break ;;
    esac
done
exec "$here/../native/clang.sh" "$@"
