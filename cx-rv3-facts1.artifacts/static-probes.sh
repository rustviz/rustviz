#!/bin/bash
# Declared statics and field loans. The generated and
# focused sets in preflight stay fixed across the base and the head.
set -euo pipefail
export TMPDIR="$RUNDIR/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01 CARGO_NET_OFFLINE=true
export PYTHONDONTWRITEBYTECODE=1 JOBS="${JOBS:-3}"
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big
test -d "$RUNDIR/$1/bin"
export PINNED="$RUNDIR/$1" RV3_CONTRACT=1 MAP=1 INVENTORY=1
export GENERATED="$PWD/scripts/attachment-tests/statics"
id=static-$1
python3 "$A/render.py" "$id" >"$B/$id.run"
test "$(grep -c ' ok ' "$B/$id.run")" = "$(find "$GENERATED" -name '*.rs'|wc -l)"
bash "$A/hovers.sh" "$id" >"$B/$id.hover"
STUDENTS="$GENERATED" bash "$A/inspect.sh" "$id-att" "$B/$id"
result=0
python3 scripts/rv3_readback.py "$B/$id" --combos "$RUNDIR/dirs/task/ref/combos/programs" \
  --generated "$B/generated" --examples "$GENERATED" --work "$B/inspect" --view "$B" \
  --out "$B/$id-face" --jobs "$JOBS" >"$B/$id-face.stats" 2>"$B/$id-face.err" || result=$?
python3 "$A/face-counts.py" "$id-face"
if [ "$result" != 0 ]; then exit "$result"; fi
python3 "$A/static-use-controls.py" "$id" >"$B/$id-use.log" 2>&1
tail -1 "$B/$id-use.log"
python3 "$A/field-use-controls.py" "$id" >"$B/$id-field-use.log" 2>&1
tail -1 "$B/$id-field-use.log"
python3 "$A/static-svg-controls.py" "$id" "$id-controls" >"$B/$id-controls.log" 2>&1
tail -1 "$B/$id-controls.log"
