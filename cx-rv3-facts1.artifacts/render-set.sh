#!/bin/bash
set -euo pipefail
: "${RUNDIR:?export RUNDIR}"
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big
export TMPDIR=$RUNDIR/tmp RUSTUP_TOOLCHAIN=nightly-2026-05-01
export PINNED=${1:?install root} JOBS=${JOBS:-10} CARGO_NET_OFFLINE=true PYTHONDONTWRITEBYTECODE=1
unset CARGO_TARGET_DIR RV3_TOOLTIP_LOG RV3_TOOLTIP_V2 RV3_RUSTC_EVENTS RV3_CONTRACT RV3_FACT_MAP INVENTORY MAP QUICK GENERATED
test -x "$PINNED/bin/rv-plugin-driver"
tag=$2
function render_group {
    local name="$1" count="$2"
    if [[ -e $B/$name ]]; then echo "Please use a new tag. $name already exists" >&2; exit 1; fi
    date -u
    python3 "$A/render.py" "$name" >"$B/$name.run"
    test "$(grep -c ' ok ' "$B/$name.run")" = "$count"
    test "$(wc -l <"$B/$name.run")" = "$count"
    echo "$name $count ok"
}
normal=$(find rustviz-plugin/tests "$RUNDIR/dirs/task/ref/combos/programs" -name '*.rs' | wc -l)
if [[ $tag = off-* ]]; then render_group "$tag" "$normal"; exit 0; fi
export RV3_CONTRACT=1 INVENTORY=1 MAP=1
for group in "${@:3}"; do
    case "$group" in
    normal) unset GENERATED; render_group "$tag" "$normal";;
    examples|generated|legacy) export GENERATED="$B/$group"; render_group "$group-$tag" "$(find "$GENERATED" -name '*.rs'|wc -l)";;
    *) exit 2;;
    esac
done
date -u
