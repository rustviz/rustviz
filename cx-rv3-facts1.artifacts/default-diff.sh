#!/bin/bash
set -euo pipefail
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big
export TMPDIR="$RUNDIR/tmp" CARGO_NET_OFFLINE=true RUSTUP_TOOLCHAIN=nightly-2026-05-01
id=$1
export PINNED="$RUNDIR/$id-root"
unset CARGO_TARGET_DIR RV3_TOOLTIP_LOG RV3_TOOLTIP_V2 RV3_RUSTC_EVENTS RV3_CONTRACT RV3_FACT_MAP INVENTORY MAP QUICK GENERATED
for k in "examples-$id" "$id" "generated-$id"; do
    unset GENERATED
    case "$k" in
        examples*) export GENERATED="$B/examples";;
        generated*) export GENERATED="$B/generated";;
    esac
    test ! -e "$B/off-$k"
    echo "$k" "$(date -u)"
    python3 "$A/render.py" "off-$k" >"$B/off-$k.run"
    grep -c ' ok ' "$B/off-$k.run"
    grep ' fail ' "$B/off-$k.run" || true
done
# The two existing unsupported diagnostics must match the archive byte for byte.
# Any changed diagnostic or any other render error is a failed comparison.
python3 "$A/compare-paint.py" "$id-off-diff" "off-examples-${BASE_FOCUSED:-base}" "off-examples-$id" off-start "off-$id" off-generated-start "off-generated-$id" >"$B/$id-off-diff.log"
python3 "$A/lane-probes.py" "$id-probes" "$id-off-diff" >"$B/$id-probes.log"
