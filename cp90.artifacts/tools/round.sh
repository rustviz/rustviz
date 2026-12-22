#!/bin/sh
# round.sh DIR TAG: one round on all programs seen so far: build, draw (TAG for seen.txt, ATAG for batchA.txt), ask rustc.
t=$(dirname "$0"); a=$t/..
"$t/go.sh" "$1/$2" $(cat "$a/seen.txt") || exit 1
python3 "$t/probe.py" "$1/$2" $(cat "$a/seen.txt") > "$1/probe-$2.txt" &
RV3_ACCOUNT=1 RV3_FACTS=1 JOBS=3 python3 "$t/render.py" "$1/A$2" $(cat "$a/batchA.txt")
wait; tail -2 "$1/probe-$2.txt"
