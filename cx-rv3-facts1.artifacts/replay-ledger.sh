#!/bin/bash
# The legacy score and both new ledgers are distinct measurements.
# Preserve status 1 for an incomplete ledger. Continue to the audits
# even in that case. Unexpected failures always stop the run.
set -euo pipefail
function measure_coverage() {
    local how=$1;shift
    local status=0
    "$@" || status=$?
    if ! test -s "$B/$how.stats" || test -s "$B/$how.err";then
        tail -30 "$B/$how.err"
        exit 2
    fi
    python3 - "$B/$how.stats" "$status" <<'PY'
import json,sys
rows=json.load(open(sys.argv[1]))
total=sum(x["total"] for x in rows.values())
missing=sum(x.get("missing",0) for x in rows.values())
print(sys.argv[1],"inventory",total,"missing",missing,"status",sys.argv[2])
assert (missing>0)==bool(int(sys.argv[2])) and int(sys.argv[2]) in [0,1]
PY
}
function sensitivity_pass() {
    python3 "$A/operator-sensitivity.py" start final pair-start oldpanels latest unary
}
bash "$A/replay-output.sh"
python3 "$A/bridge-compare.py" start final pair-start |tee "$B/paired-bridge.log"
for q in "latest final" "oldpanels pair-start";do
    read -r key dataset <<<"$q"
    measure_coverage "$key" bash "$A/measure-keys.sh" "$dataset" "$key"
    cat "$B/$key.stats" "$B/$key-audit"
    test ! -s "$B/$key-warnings.tsv" || wc -l "$B/$key-warnings.tsv"
done
python3 "$A/key-diff.py" oldpanels pair-start latest final >"$B/latest-diff"
cat "$B/latest-diff"
python3 "$A/paired-loss.py" oldpanels latest final paired-loss |tee "$B/paired-loss.log"
SELECT_DUMPS=1 python3 "$A/paired-inspect.py" final paired-loss
python3 "$A/nll65.py" paired-loss-nll.jsonl >"$B/paired-loss-nll.log"
SELECT_DUMPS=0 python3 "$A/paired-inspect.py" final paired-loss |tee "$B/paired-inspect.log"
sensitivity_pass >"$B/unary.log"
for q in unary-start unary;do
    measure_coverage "$q" bash "$A/ledger.sh" "$q" "$q"
done
sensitivity_pass >>"$B/unary.log"
head -3 "$B/unary.log"
# Retain the real decision on all operations, also for the historical gaps.
cat "$B/latest-counts"
