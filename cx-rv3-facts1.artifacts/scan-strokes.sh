#!/bin/bash
# The supplemental stroke checker has unresolved warnings on the original
# placement of strokes. Keep every issue and distinguish a crash.
set -eu
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big
render=$1
id=$2
export JOBS=$(printenv JOBS || echo 4)
sets=("$B/$render" "$B/examples-$render" "$B/generated-$render")
bash "$A/cuts.sh" "${sets[@]}" >"$B/$id-cuts" 2>&1
rc=0
bash "$A/strokes.sh" "$id-strokes" "${sets[@]}" >"$B/$id-strokes.log" 2>&1 || rc=$?
echo "$rc" >"$B/$id-strokes.status"
test "$rc" -le 1
python3 "$A/stroke-count.py" "$id-strokes" >"$B/$id-stats"
grep '^all ' "$B/$id-stats"
if [[ $# -ge 3 ]]; then
    python3 "$A/component-strokes.py" "$3" "$id-strokes" >"$B/$id-contrast.tsv" 2>"$B/$id-contrast.stats"
    cat "$B/$id-contrast.stats"
fi
