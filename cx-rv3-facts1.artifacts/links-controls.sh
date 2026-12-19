#!/bin/bash
# Check the independent reader against each author's negative trials.
set -eu
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big
export PYTHONPATH="$A:$PYTHONPATH"
render=$1
prefix=$2
shift 2
rc=0
for rule in "$@";do
    for kind in controls svg;do
        label="$prefix-$rule-$kind"
        if python3 "$A/links/$rule-$kind.py" "$render" >"$B/$label.log" 2>"$B/$label.err";then
            echo "$label $(tail -1 "$B/$label.log" |cut -c1-125)"
        else
            echo "failed $label"
            tail -6 "$B/$label.err" |cut -c1-205
            rc=1
        fi
    done
done
exit "$rc"
