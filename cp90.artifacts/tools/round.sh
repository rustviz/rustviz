#!/bin/sh
# round.sh DIR TAG: one round on all programs seen so far: build, then draw seen.txt (TAG), batchA.txt (ATAG) and compared.txt (CTAG), and ask rustc about seen.txt.
t=$(dirname "$0"); a=$t/..
"$t/go.sh" "$1/$2" $(cat "$a/seen.txt") || exit 1
export RV3_ACCOUNT=1 RV3_FACTS=1
python3 "$t/probe.py" "$1/$2" $(cat "$a/seen.txt") > "$1/probe-$2.txt" &
JOBS=3 python3 "$t/render.py" "$1/A$2" $(cat "$a/batchA.txt"); JOBS=3 python3 "$t/render.py" "$1/C$2" $(cat "$a/compared.txt")
wait; tail -2 "$1/probe-$2.txt"
