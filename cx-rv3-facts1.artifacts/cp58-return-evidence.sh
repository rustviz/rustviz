#!/bin/bash
set -euo pipefail
B="$RUNDIR/big"
M="$B/return58-mir"
export TMPDIR="$RUNDIR/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01
mkdir -p "$M"
for f in rustviz-plugin/tests/{for_break_drops,temporary_drop_early_exit,ref_static_lender_branches,match_macro_arm_name_reused,match_scrutinee_move,temporary_scrutinee_partly_moved}.rs "$RUNDIR"/dirs/task/ref/combos/programs/nested_match_diverging_inner_inits_outer.rs "$B/generated/seed97001_002571.rs" cx-rv3-facts1.artifacts/pass-extra/iterator_result.rs;do
    rustc --edition 2024 --crate-type lib --emit mir --out-dir "$M" -Awarnings \
        -Zdump-mir-dir="$M" '-Zdump-mir=renumber|ElaborateDrops' -Zdump-mir-exclude-pass-number \
        -Zmir-include-spans=yes "$f"
    echo "accepted ${f##*/}"
done
