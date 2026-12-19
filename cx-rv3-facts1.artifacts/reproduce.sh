#!/bin/bash
# From the checkout root, bash cx-rv3-facts1.artifacts/reproduce.sh /absolute/new/work_area
set -euo pipefail
export RUNDIR="${1:?Pass a new absolute path outside this checkout}"
[[ "$RUNDIR" == /* && "$RUNDIR" != /*/../* && "$RUNDIR" != "$PWD" && "$RUNDIR" != "$PWD"/* ]]
selected="${2:-all}"
case "$selected" in
    all|base|after-base) ;;
    *) echo "Expected all, base or after-base" >&2;exit 2;;
esac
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
    bash "$A/replay-$key.sh" 2>&1 |tee "$B/replay-$key.log" || return $?
    date -u >"$B/$key.done"
}
if [[ $selected = base || $selected = all ]];then
    stage base
    stage legacy
    if [[ $selected = base ]];then exit 0;fi
fi
test -s "$B/base.done"
test -s "$B/legacy.done"
stage product
# The product is now frozen. The two following workloads use separate
# output directories. Wait for the gate even on a reader failure.
stage gates &
gate_pid=$!
status=0
stage ledger || status=1
stage checker || status=1
stage review83 || status=1
wait "$gate_pid" || status=1
test "$status" = 0
for key in base legacy product gates ledger checker review83;do
    test -s "$B/$key.done"
done
echo "Measurements complete under $B"
cat "$B/latest.stats"
python3 - "$B/latest.stats" <<'PY'
import json,sys
rows=json.load(open(sys.argv[1]))
unmatched=sum(x.get("missing",0) for x in rows.values())
print("Operations still open",unmatched)
raise SystemExit(bool(unmatched))
PY
