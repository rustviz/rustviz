#!/bin/sh
# step.sh TAG BASE [N] : builds, draws Book and learner into $S/bookTAG and shows the texts that differ from $S/bookBASE. (S: a scratch folder.)
cd "$(dirname "$0")/../.." || exit 1
steve build --cpu 6 --mem 1.5 -- cargo build --locked -p rustviz-plugin --message-format short 2>&1 | grep -E "error|unused variable|Finished" || true
mkdir -p "$S/bin-$1"; cp target/debug/cargo-rv-plugin target/debug/rv-plugin-driver "$S/bin-$1/"
steve build --cpu 6 --mem 1.5 -- sh -c "cat cp90.artifacts/book.txt cp90.artifacts/learner.txt | RV_BIN=$S/bin-$1 RV3_ACCOUNT=1 xargs python3 cp90.artifacts/tools/render.py $S/book$1 | tail -1"
python3 cp90.artifacts/tools/diffs.py "$S/book$2" "$S/book$1" "${3:-60}"
