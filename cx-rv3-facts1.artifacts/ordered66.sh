#!/bin/bash
# Actual release panels, browser hits, and fresh NLL dumps.
set -euo pipefail
tag=$1
for family in relay ordered;do
    python3 "$A/${family}66-check.py" "$tag" "examples-$tag" "generated-$tag" \
        >"$B/$tag-${family}66-release.jsonl" 2>"$B/$tag-${family}66-release.log"
    cat "$B/$tag-${family}66-release.log"
    test ! -s "$B/$tag-${family}66-release.jsonl"
done
python3 "$A/relay66-scan.py" "$tag" "examples-$tag" "generated-$tag" \
    >"$B/$tag-relay66.jsonl" 2>"$B/$tag-relay66.log"
cat "$B/$tag-relay66.log"
test ! -s "$B/$tag-relay66.jsonl"
python3 "$A/try66-scan.py" "$tag" "examples-$tag" "generated-$tag" \
    >"$B/$tag-try66.jsonl" 2>"$B/$tag-try66.log"
cat "$B/$tag-try66.log"
python3 "$A/nll65.py" "$tag-try66.jsonl" >"$B/$tag-ordered66-dumps"
tail -1 "$B/$tag-ordered66-dumps"
python3 "$A/ordered66-mir.py" "$tag" "$tag-try66.jsonl" \
    >"$B/$tag-writes66-check.jsonl" 2>"$B/$tag-writes66-check.log"
cat "$B/$tag-writes66-check.log"
