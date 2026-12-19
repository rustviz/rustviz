#!/bin/bash
# Full SVG diff against the base with that build's own viewer.
set -euo pipefail
unset EARLIER_ROOT
python3 "$A/release-output.py" start final release >"$B/release.log"
tail -1 "$B/release.log"
python3 "$A/release-layout.py" start final release |tee "$B/release-layout.log"
python3 "$A/release-loss.py" start final release >"$B/release-lost.log"
head -1 "$B/release-lost.log"
python3 "$A/release-sample.py" release >"$B/release-sample.jsonl" 2>"$B/release-sample.log"
python3 "$A/release-review.py" release >"$B/release-review.jsonl"
python3 "$A/nll65.py" release-sample.jsonl release-review.jsonl >"$B/release-dumps.log"
python3 "$A/release-mir.py" final release >"$B/release-mir.log"
python3 "$A/release-retire.py" final release >"$B/release-retired.log"
python3 "$A/release-probes.py" release >"$B/release-probes.jsonl"
python3 "$A/release-judgments.py" final release |tee "$B/release-judgments.log"
cat "$B/release-sample.log" "$B/release-dumps.log" "$B/release-retired.log"
awk -F '\t' 'NR==1||$1=="book"' "$B/release-programs.tsv" >"$B/release-book.tsv"
