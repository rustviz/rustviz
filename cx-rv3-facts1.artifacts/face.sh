#!/bin/bash
set -eu
R=$RUNDIR
B=$R/big
export TMPDIR=$R/tmp
out=$B/$1
shift
python3 scripts/rv3_readback.py "$@" --combos "$R/dirs/task/ref/combos/programs" --examples "$B/examples" --generated "$B/generated" --work "$B/inspect" --view "$B" --out "$out" --jobs "$JOBS" >"$out.stats" 2>"$out.err"
