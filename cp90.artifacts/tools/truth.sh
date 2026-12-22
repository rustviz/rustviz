#!/bin/sh
# truth.sh DIR TAG LISTS...: draw the programs of the lists (each once) into DIR/TAG and give the pages to the independent check (scripts/text_truth.py). No build.
t=$(dirname "$0"); d=$1; g=$2; shift 2
p=$(cat "$@" | sort -u)
RV3_ACCOUNT=1 python3 "$t/render.py" "$d/$g" $p || exit 1
python3 "$t/../../scripts/text_truth.py" --pages "$d/$g" --out "$d/truth-$g.tsv" $p > "$d/truth-$g.txt"
tail -7 "$d/truth-$g.txt"
