#!/bin/bash
set -euo pipefail
A=$PWD/cx-rv3-facts1.artifacts
W=$RUNDIR/big/own-04-$1
mkdir -p "$W"/{p,tmp,out}
cp scripts/attachment-tests/b0[1-8].rs "$W/p"
PYTHONPATH=$A python3 - "$1" "$W/out" <<'PY'
from read import *
for i in range(1,9):
    f, = [x for x in files(sys.argv[1]) if x.name==f'b0{i}.rs.z']
    (Path(sys.argv[2])/f'b0{i}.json').write_bytes(zlib.decompress(f.read_bytes()))
PY
python3 "$A/cmp2.py" "$W" | tee "$W/results"
grep -x 'claims tested 95 mismatches 0' "$W/results"
