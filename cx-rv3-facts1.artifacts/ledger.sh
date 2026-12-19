#!/bin/bash
set -eu
B="$RUNDIR/big"
tag=$1
report=$2
shift 2
view="rustviz-lib/src/helpers.js"
if [[ $tag = start || $tag = *-start || $tag = *-base ]];then
    view=$RUNDIR/base-src/$view
fi
python3 scripts/rv3_ledger.py "$B/$tag" --viewer "$view" --combos "$RUNDIR/dirs/task/ref/combos/programs" \
    --work "$B/inspect" --out "$B/$report.ledger.gz" --jobs "${JOBS:-6}" "$@" >"$B/$report.stats" 2>"$B/$report.err"
