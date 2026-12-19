#!/bin/bash
set -eu
A="$PWD/cx-rv3-facts1.artifacts"
B="$RUNDIR/big"
tag=$1
out=${2:-$tag}
export PYTHONDONTWRITEBYTECODE=1 TMPDIR=$RUNDIR/tmp
rc=0
python3 "$A/check-links.py" "$tag" drops scrutinee >"$B/$out-check-links" || rc=1
for group in input-controls book-evidence replace-controls invoke-controls book-controls static-controls member-controls shared-controls staged-write-controls receiver-controls component-controls adjacent-controls phase-controls pointer-controls return-controls question-controls;do
    JOBS=${JOBS:-4} python3 "$A/$group.py" "$tag" >"$B/$out-$group" || {
        echo "$group failed"
        rc=1
    }
    tail -1 "$B/$out-$group"
done
exit "$rc"
