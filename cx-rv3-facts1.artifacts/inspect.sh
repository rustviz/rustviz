#!/bin/bash
set -euo pipefail
: "${RUNDIR:?export RUNDIR}"
B=$RUNDIR/big
export TMPDIR=$RUNDIR/tmp RUSTUP_TOOLCHAIN=nightly-2026-05-01
export JOBS=${JOBS:-9} PYTHONDONTWRITEBYTECODE=1
name=$1
shift
python3 scripts/rv3_attachments.py "$@" --combos "$RUNDIR/dirs/task/ref/combos/programs" --generated "${STUDENTS:-$B/generated}" --examples "$B/examples" --work "$B/inspect" --output "$B/$name.jsonl" --jobs "$JOBS" >"$B/$name.stats"
