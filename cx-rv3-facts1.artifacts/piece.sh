#!/bin/bash
# After preflight and pointer captures. Keep negative ledgers for diagnosis.
set -euo pipefail
id=$1
previous=$2
name=$3
stamp=$4
B=$RUNDIR/big
A=$PWD/cx-rv3-facts1.artifacts
export JOBS=${JOBS:-4}
groups=("examples-$previous" "examples-$id" "$previous" "$id" "generated-$previous" "generated-$id")
date -u
python3 "$A/compare-paint.py" "$name-paint" "${groups[@]}" >"$B/$name-paint.log"
python3 "$A/witness-diff.py" "w$name" "${groups[@]}" >"$B/w$name.log"
python3 "$A/invoke-controls.py" "$id" >"$B/$id-invoke"
python3 "$A/replace-controls.py" "$id" >"$B/$id-ctrl"
python3 "$A/check-links.py" "$id" drops >"$B/$stamp-ctrl"
date -u
ledger=0
bash "$A/ledger.sh" "$id" "$stamp" || ledger=$?
test "$ledger" -le 1
test -s "$B/$stamp.stats"
python3 "$A/ledger-stats.py" "$stamp" "$id" >"$B/$stamp-counts"
echo "ledger (0 means no missing keys) $ledger"
date -u
