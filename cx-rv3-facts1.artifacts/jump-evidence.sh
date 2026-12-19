#!/bin/bash
set -euo pipefail
A=$PWD/cx-rv3-facts1.artifacts
B=$RUNDIR/big/jump-mir
export TMPDIR="$RUNDIR/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01
mkdir -p "$B"
rustc --version --verbose
for p in "$A"/review51/{a13,a14,a33,a34,b01,b02,b04}_*.rs \
    scripts/attachment-tests/b05.rs rustviz-plugin/tests/{loop_value_returned_1171,crfix3_labeled_continue_break,for_iterator_break_outer,else_if_chain_in_left_arm_1539,intj_d33_pass_guard}.rs \
    rustviz-plugin/tests/{book/m_10_for_range_break,loop_break_value_cond_receivers,loop_break_value_local,for_tuple_pattern_move,issue_1909_named_lender,exit_maybe_init_1436,exit_maybe_moved_1194,rtfix1_rt18_iter_mut_break_keep_ref}.rs \
    "$RUNDIR"/dirs/task/ref/combos/programs/{break_outer_labeled_loop_drops_two_nested_scopes,labeled_loop_borrow_released_on_break_outer,continue_drops_loop_locals_in_reverse_order,continue_outer_drops_inner_and_outer_iter_locals}.rs \
    "$RUNDIR"/big/generated/seed97001_{001728,002738}.rs \
    "$A"/jump-extra/while_precursor.rs; do
    rustc --edition 2024 --crate-type lib --emit mir --out-dir "$B" -Awarnings \
      -Zdump-mir-dir="$B" '-Zdump-mir=renumber|ElaborateDrops' -Zdump-mir-exclude-pass-number \
      -Zmir-include-spans=yes "$p"
    echo "accepted ${p##*/}"
done
