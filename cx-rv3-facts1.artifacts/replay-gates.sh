#!/bin/bash
# Run after the install and per-mode budget gate. The strict workspace
# command includes the default corpus gate. Also run the named filters.
set -euo pipefail
ok=0
bash "$A/gate.sh" final workspace oracles-off issues-off oracles issues || ok=1
for c in workspace oracles-off issues-off oracles issues;do
    echo "$c"
    grep -E '(oracle: [0-9]|test result:)' "$B/final-gates/$c.log" |sort|uniq -c || ok=1
done
# Recheck both original budgets during the same eight-way differential
# run as the integration host. Require exact path coverage as well.
bash "$A/loaded60.sh" final loaded-final || ok=1
cmp "$B/final-gates/install.sha" "$B/loaded-final/install.sha"
wc -l "$B/loaded-final/inputs"
test ! -s "$B/loaded-final/shards.diff"
exit "$ok"
