#!/bin/bash
# Read both panels and the complete audit, even if the renderer exited normally.
set -euo pipefail
B=$RUNDIR/big
A=$PWD/cx-rv3-facts1.artifacts
old=$1
new=$2
shift 2
export TMPDIR="$RUNDIR/tmp" PYTHONDONTWRITEBYTECODE=1
tag=$old$({ echo "$new" |sed 's/^v//'; })
phase=phase$(echo "$new"|sed 's/^v//')
grep -E "^$new [0-9]+ ok" "$B/$new-render.log"
grep -E "^examples-$new [0-9]+ ok" "$B/$new-render.log"
grep -E "^generated-$new [0-9]+ ok" "$B/$new-render.log"
sets=("$new" "examples-$new" "generated-$new")
pairs=("$old" "$new" "examples-$old" "examples-$new" "generated-$old" "generated-$new")
export JOBS=${JOBS:-2}
jobs=()
python3 "$A/publication.py" "${sets[@]}" >"$B/$new-publication" & jobs+=($!)
python3 "$A/plain-borrow.py" "${sets[@]}" >"$B/$phase.tsv" 2>"$B/$phase.stats" & jobs+=($!)
python3 "$A/compare-paint.py" "$tag" "${pairs[@]}" >"$B/$tag-paint.log" & jobs+=($!)
python3 "$A/witness-diff.py" "$tag-witness" "${pairs[@]}" >"$B/$tag-witness.log" & jobs+=($!)
python3 "$A/join-audit.py" "${sets[@]}" >"$B/$new-joined-audit-all" 2>&1 & jobs+=($!)
rc=0
for pid in "${jobs[@]}";do wait "$pid" || rc=1;done
cat "$B/$new-publication" "$B/$tag-paint.log" "$B/$tag-witness.log"
tail -1 "$B/$phase.stats"
exit $rc
