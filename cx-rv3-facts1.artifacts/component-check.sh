#!/bin/bash
set -euo pipefail
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big
base=$1
new=$2
prefix=$3
JOBS=$(printenv JOBS || echo 3) python3 "$A/component-delta.py" "$base" "$new" --inventory >"$B/$prefix.tsv" 2>"$B/$prefix.stats"
python3 "$A/box-field-additions.py" "$new" "$B/$prefix.tsv" --probe >"$B/$prefix-edits.jsonl" 2>"$B/$prefix-edits.stats"
python3 "$A/box-second-edits.py" "$B/$prefix-edits.jsonl" >"$B/$prefix-second"
cat "$B/$prefix.stats" "$B/$prefix-edits.stats"
tail -1 "$B/$prefix-second"
