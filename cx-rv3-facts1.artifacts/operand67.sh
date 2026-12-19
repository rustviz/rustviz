#!/bin/bash
# Independently recognized readings, plus compiler dumps for a wider
# sample selected from the release proofs (including both guard exits).
set -euo pipefail
tag=$1
python3 "$A/operand67-check.py" "$tag" "examples-$tag" "generated-$tag" \
    >"$B/$tag-operands.jsonl" 2>"$B/$tag-operands.log"
cat "$B/$tag-operands.log"
test ! -s "$B/$tag-operands.jsonl"
python3 "$A/order67-scan.py" "$tag" "examples-$tag" "generated-$tag" \
    >"$B/$tag-order67.jsonl" 2>"$B/$tag-order67.log"
cat "$B/$tag-order67.log"
python3 "$A/nll65.py" "$tag-order67.jsonl" >"$B/$tag-order67-dumps"
tail -1 "$B/$tag-order67-dumps"
python3 "$A/order67-mir.py" "$tag" strict >"$B/$tag-order67-nll.jsonl" 2>"$B/$tag-order67-nll.log"
cat "$B/$tag-order67-nll.log"
