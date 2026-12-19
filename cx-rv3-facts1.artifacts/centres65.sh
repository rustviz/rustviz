#!/bin/bash
set -euo pipefail
B=$RUNDIR/big
export TMPDIR=$RUNDIR/tmp
tag=$1
shift
dest="$B/$tag-centres"
pids=()
for ((i=0;i<${JOBS:-4};++i));do
    SHARD=$i/${JOBS:-4} node scripts/rv3_shared_centres.mjs "${VIEWER:-rustviz-lib/src/helpers.js}" "$@" >"$dest.$i.jsonl" 2>"$dest.$i.log" &
    pids+=($!)
done
rc=0
for pid in "${pids[@]}";do wait "$pid" || rc=1;done
test "$rc" -eq 0
cat "$dest".*.jsonl >"$dest.jsonl"
grep -h '^{' "$dest".*.log >"$dest.log"
python3 - "$dest" <<'PY'
import json,sys,collections
s=collections.Counter()
for line in open(sys.argv[1]+'.log'):s.update(json.loads(line)['counts'])
print(s)
PY
