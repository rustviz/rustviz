#!/bin/sh
# measure.sh TAG OUT_DIR FINDS_DIR : copies the built program, then runs the full truth check and the readers' lists on the copy
# (a build can run meanwhile). Results: OUT_DIR/TAG.{tsv,causes,standing}.
cd "$(dirname "$0")/../.." || exit 1
g=$1; o=$2; f=$3; mkdir -p "$o/bin-$g"; [ -x "$o/bin-$g/rv-plugin-driver" ] || cp target/debug/cargo-rv-plugin target/debug/rv-plugin-driver "$o/bin-$g/"
RV_BIN="$o/bin-$g" python3 scripts/text_truth.py --out "$o/$g.tsv" $(cat cp90.artifacts/truthcheck/programs.txt) > "$o/$g.log" 2>&1
python3 cp90.artifacts/tools/truthcauses.py "$o/$g.tsv" 8 > "$o/$g.causes"
RV_BIN="$o/bin-$g" RV3_ACCOUNT=1 python3 cp90.artifacts/tools/render.py "$o/pages-$g" $(cat cp90.artifacts/fresh2.txt "$o/old5.txt") | tail -1
for s in fresh old; do echo "######## $s"; python3 cp90.artifacts/tools/standing.py "$o/pages-$g" "$f"/$s*.tsv; done > "$o/$g.standing"
head -1 "$o/$g.causes"; grep "^#\|rows that" "$o/$g.standing"
