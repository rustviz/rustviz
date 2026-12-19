#!/bin/bash
set -euo pipefail
B=$RUNDIR/big
A=$PWD/cx-rv3-facts1.artifacts
for file in rustviz-lib/src/helpers.js playground/frontend/public/ex-assets/helpers.js mdbook-rustviz/test-book/mdbook_plugin/helpers.js;do
    echo "$file"
    node scripts/rv3_pattern_pairs.mjs "$file" "$B/$1"
    node scripts/rv3_loan_order.mjs "$file" "$B/$1"
    node scripts/rv3_call_order.mjs "$file" "$B/$1"
    node scripts/rv3_body_boundary.mjs "$file" "$B/$1"
    node scripts/rv3_brief_pairs.mjs "$file" "$B/$2"
    node "$A/brief-join.mjs" "$file" "$2"
done
