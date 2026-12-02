#!/bin/sh
# Use one executable per compiled format. The build-local seed and receipt
# remain private to the individual Tectonic request.
export PATH="${PATH#"${0%/*}:"}"
job_file="${TIPTOPTYP_BIBER_REPLAY_JOB:?}/biber"
unset TIPTOPTYP_BIBER_REPLAY_JOB
. "$job_file"
