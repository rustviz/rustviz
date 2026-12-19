#!/bin/bash
# Diagnostic baseline from the CP16 checkout. Its use of the internal
# census is confined to the historical gap list, never the new score.
set -euo pipefail
status=0
python3 "$R/base-src/scripts/rv3_rustc_events.py" --cache "$B/start" -o "$B/old-start.gz" -j 3 >"$B/old-start.log" || status=$?
echo "CP16 legacy reader exit $status"
test "$status" = 1
python3 "$A/legacy-gaps.py" start >"$B/lg-start.log"
grep ^suite "$B/lg-start.log"
test "$(wc -l <"$B/lg-start.jsonl")" -eq 7624
