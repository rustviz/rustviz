#!/bin/sh
# check.sh TAG OUT_DIR : the truth check on Book, learner and the unseen sets c1 to c4, with a copy of the built program; then its
# contradictions by cause. Results: OUT_DIR/TAG.tsv, OUT_DIR/TAG.cause. (About four minutes on six cores.)
cd "$(dirname "$0")/../.." || exit 1
g=$1; o=$2; mkdir -p "$o/bin-$g"; cp target/debug/cargo-rv-plugin target/debug/rv-plugin-driver "$o/bin-$g/"
{ cat cp90.artifacts/book.txt cp90.artifacts/learner.txt; ls cp90.artifacts/fresh3/*.rs cp90.artifacts/fresh4/*.rs cp90.artifacts/fresh5/*.rs cp90.artifacts/fresh6/*.rs cp90.artifacts/fresh7/*.rs; } | tr ' ' '\n' | grep . > "$o/$g.list"
RV_BIN="$o/bin-$g" xargs python3 scripts/text_truth.py --jobs "${JOBS:-9}" --out "$o/$g.tsv" < "$o/$g.list" > "$o/$g.log" 2>&1
python3 cp90.artifacts/tools/bycause.py "$o/$g.tsv" 4 > "$o/$g.cause"; tail -3 "$o/$g.log"; head -1 "$o/$g.cause"
