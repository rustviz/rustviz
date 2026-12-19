#!/bin/bash
set -eu
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big
export PYTHONDONTWRITEBYTECODE=1 TMPDIR=$RUNDIR/tmp RUSTUP_TOOLCHAIN=nightly-2026-05-01 CARGO_NET_OFFLINE=true
id=$1
if [[ ${PREINSTALLED:-0} != 1 ]]; then bash "$A/install.sh" "$id"; fi
export PATH="$RUNDIR/$id-root/bin:$PATH"
export JOBS=8
bash "$A/render-set.sh" "$RUNDIR/$id-root" "$id" examples normal generated >"$B/$id-render.log"
pids=()
{
    for set in "examples-$id" "$id" "generated-$id";do
        JOBS=4 bash "$A/hovers.sh" "$set" || exit 1
    done
} >"$B/$id-hovers.log" 2>&1 &
pids+=($!)
JOBS=5 bash "$A/inspect.sh" "$id-att" "$B/$id" "$B/generated-$id" "$B/examples-$id" &
pids+=($!)
JOBS=5 python3 scripts/rv3_attachment_words.py "$B/$id" "$B/generated-$id" "$B/examples-$id" >"$B/$id-words" 2>"$B/$id-words.stats" &
pids+=($!)
python3 "$A/book-words.py" start "$id" >"$B/$id-book"
python3 "$A/limits.py" "$id" "generated-$id" "examples-$id" >"$B/$id-limits" 2>"$B/$id-limits.stats" &
pids+=($!)
failed=0
for p in "${pids[@]}"; do wait "$p" || { echo "check $p failed"; failed=1; }; done
test "$failed" = 0
JOBS=9 bash "$A/face.sh" "$id-face" "$B/examples-$id" "$B/$id" "$B/generated-$id"
