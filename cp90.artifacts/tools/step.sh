#!/bin/sh
# step.sh TAG BASE [N] : builds, draws the 100 read programs (set100.txt), Book and learner into $S/setTAG and $S/bookTAG,
# counts the forms of the 100 and shows the texts that differ from BASE's. (S: a scratch folder.)
cd "$(dirname "$0")/../.." || exit 1
steve build --cpu 8 --mem 1.5 -- cargo build --locked -p rustviz-plugin --message-format short 2>&1 | grep -E "error|account/.*unused|never used|Finished"
mkdir -p "$S/bin-$1"; cp target/debug/cargo-rv-plugin target/debug/rv-plugin-driver "$S/bin-$1/"
steve build --cpu 8 --mem 1.5 -- sh -c "cat cp90.artifacts/set100.txt | RV_BIN=$S/bin-$1 RV3_ACCOUNT=1 xargs python3 cp90.artifacts/tools/render.py $S/set$1 | tail -1; cat cp90.artifacts/book.txt cp90.artifacts/learner.txt | RV_BIN=$S/bin-$1 RV3_ACCOUNT=1 xargs python3 cp90.artifacts/tools/render.py $S/book$1 | tail -1"
grep -h "^warning" "$S/set$1"/*.txt | wc -l; grep -l "^warning" "$S/book$1"/*.txt | wc -l
python3 cp90.artifacts/tools/forms.py "$S/set$1" > "$S/forms-$1.txt"; head -6 "$S/forms-$1.txt"
python3 cp90.artifacts/tools/diffs.py "$S/set$2" "$S/set$1" "${3:-60}"
