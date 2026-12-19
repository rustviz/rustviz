#!/bin/bash
# From the checkout root, bash cx-rv3-facts1.artifacts/reproduce.sh /absolute/new/work_area
set -euo pipefail
export RUNDIR="${1:?Pass a new absolute path outside this checkout}"
[[ "$RUNDIR" == /* && "$RUNDIR" != /*/../* && "$RUNDIR" != "$PWD" && "$RUNDIR" != "$PWD"/* ]]
selected="${2:-all}"
if [[ $selected = all || $selected = base ]];then test ! -e "$RUNDIR";fi
unset CARGO_TARGET_DIR RV3_TOOLTIP_LOG RV3_TOOLTIP_V2 RV3_RUSTC_EVENTS RV3_CONTRACT RV3_FACT_MAP RV3_FACTS RV3_CLAIMS_SHARD
unset QUICK GENERATED COMBOS INVENTORY MAP VIEWER PINNED SAVELOG AUDIT_REUSE KEEP_FACTS
source "$PWD/cx-rv3-facts1.artifacts/prepare.sh"
cd "$PWD"
# Resolve the same libraries for the installed driver and the isolated tests.
sysroot=$(rustc --print sysroot)
host=$(rustc -vV | sed -n 's/^host: //p')
export LD_LIBRARY_PATH="$sysroot/lib:$sysroot/lib/rustlib/$host/lib:${LD_LIBRARY_PATH:-}"
rustc -vV >"$B/compiler"
node --version >"$B/node"
python3 --version >"$B/python"
cat "$B/compiler" "$B/node" "$B/python"
stage() {
    local key="$1"
    echo "$(date -u) running $key"
    bash "$A/replay-$key.sh" 2>&1 |tee "$B/replay-$key.log"
    date -u >"$B/$key.done"
}
if [[ $selected = base || $selected = all ]];then
    stage base
    if [[ $selected = base ]];then exit 0;fi
fi
test -s "$B/base.done"
echo "Final stages still in preparation" >&2;exit 2
