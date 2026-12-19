#!/bin/bash
set -euo pipefail
export TMPDIR=$RUNDIR/tmp
B=$RUNDIR/big
tag=$1
n=${JOBS:-3}
pids=()
for ((i=0; i<n; ++i)); do
    SHARD=$i/$n node scripts/rv3_hovers.mjs "${VIEWER:-rustviz-lib/src/helpers.js}" "$B/$tag" "$B/hit-$tag" >"$B/hit-$tag.$i.log" 2>&1 &
    pids+=($!)
done
failed=0
for p in "${pids[@]}"; do wait "$p" || failed=1; done
tail -qn1 "$B/hit-$tag".*.log
test "$failed" -eq 0
test "$(find "$B/$tag" -name '*.rs.z'|wc -l)" = "$(find "$B/hit-$tag" -name '*.rs.z'|wc -l)"
