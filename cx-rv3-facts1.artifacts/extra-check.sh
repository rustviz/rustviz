#!/bin/bash
# Compile, hover and independently read the review or reduced examples.
set -euo pipefail
tag=$1
pin=$2
shift 2
export TMPDIR=$RUNDIR/tmp RUSTUP_TOOLCHAIN=nightly-2026-05-01 CARGO_NET_OFFLINE=true
export PYTHONDONTWRITEBYTECODE=1
export B=$RUNDIR/big A=$PWD/cx-rv3-facts1.artifacts
export RV3_CONTRACT=1 INVENTORY=1 MAP=1 PINNED="$RUNDIR/$pin"
test -x "$PINNED/bin/rv-plugin-driver"
python3 "$A/cache-extras.py" "$@"
for suite in "$@";do
    group=${suite%-extra}
    tagset="$group-$tag"
    export GENERATED="$A/$suite"
    count=$(find "$GENERATED" -type f -name '*.rs' |wc -l)
    test "$count" -gt 0
    export JOBS=${EXTRA_JOBS:-2}
    if ((JOBS>count));then JOBS=$count;fi
    python3 "$A/render.py" "$tagset" >"$B/$tagset.run"
    test "$(grep -c ' ok ' "$B/$tagset.run")" -eq "$count"
    test "$(wc -l <"$B/$tagset.run")" -eq "$count"
    bash "$A/hovers.sh" "$tagset" >"$B/$tagset.hit" 2>&1
    python3 scripts/rv3_readback.py "$B/$tagset" --combos "$RUNDIR/dirs/task/ref/combos/programs" \
        --examples "$GENERATED" --generated "$B/generated" --work "$B/inspect" --view "$B" \
        --out "$B/$tagset-face" --jobs "$JOBS" >"$B/$tagset-face.stats" 2>"$B/$tagset-face.err"
    echo "$tagset $count"
done
