#!/bin/sh
# unseen.sh DIR TAG LIST: draw programs nobody has read, without building, and ask rustc.
t=$(dirname "$0")
RV3_ACCOUNT=1 RV3_FACTS=1 python3 "$t/render.py" "$1/$2" $(cat "$3") || exit 1
python3 "$t/probe.py" "$1/$2" $(cat "$3") > "$1/probe-$2.txt"; tail -2 "$1/probe-$2.txt"
