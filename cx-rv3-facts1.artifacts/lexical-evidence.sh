#!/bin/bash
# The slot and the closing brace must agree, even across shadowing.
set -euo pipefail
export TMPDIR="$RUNDIR/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01
M="$RUNDIR/big/lexical-mir"
mkdir -p "$M"
rustc --version --verbose
for src in rustviz-plugin/tests/{arm_local_ref_caller_end_1502,shared_column_let_new_binding,stored_borrow_end_in_arms_997,typed_loan_holders,rv3_facts_review_1833,shapes/cr_p06_async,edition2024/chain_assigns_ref_603,edition2024/box_contents_moved_by_chain_940}.rs;do
    rustc --edition 2024 --crate-type lib --emit mir --out-dir "$M" -Awarnings \
        -Zdump-mir-dir="$M" -Zdump-mir=renumber -Zdump-mir-exclude-pass-number -Zmir-include-spans=yes "$src"
    echo "accepted $src"
done
