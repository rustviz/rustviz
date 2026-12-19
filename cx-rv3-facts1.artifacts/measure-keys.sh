#!/bin/bash
# Keep the reader's actual exit status, including 1 on uncredited operations.
set -eu
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big
build=$1
out=$2
rc=0
bash "$A/ledger.sh" "$build" "$out" || rc=$?
echo "$rc" >"$B/$out.status"
if ! test -s "$B/$out.stats"; then tail -24 "$B/$out.err";exit 2;fi
python3 "$A/ledger-stats.py" "$out" "$build" >"$B/$out-counts"
if [ $# -ge 3 ];then
    python3 "$A/links-audit.py" "$build" "$out" "$3" >"$B/$out-audit"
    python3 "$A/key-diff.py" "$3" "$build" "$out" "$build" >"$B/$out-diff"
    cat "$B/$out-diff"
else
    python3 "$A/links-audit.py" "$build" "$out" >"$B/$out-audit"
fi
exit "$rc"
