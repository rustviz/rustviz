#!/bin/bash
# Run after the install and per-mode budget gate. The strict workspace
# command includes the default corpus gate. Also run the named filters.
set -euo pipefail
bash "$A/gate.sh" final workspace oracles-off issues-off oracles issues shards
for c in workspace oracles-off issues-off oracles issues;do
    echo "$c"
    grep -E '(oracle: [0-9]|test result:)' "$B/final-gates/$c.log"
done
wc -l "$B/final-gates/inputs"
test ! -s "$B/final-gates/shards.diff"
