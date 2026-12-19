#!/bin/bash
set -euo pipefail
A=$PWD/cx-rv3-facts1.artifacts
M=$RUNDIR/big/method-mir
export TMPDIR="$RUNDIR/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01
mkdir -p "$M"
rustc --version --verbose
for src in "$A"/{method-extra,stress57-extra}/*.rs rustviz-plugin/tests/{struct_literal_moves_1143,downgraded_ref_into_holder_1570,crfix2_twophase_multirow,iflet_call_value_borrow_row_1548}.rs \
  rustviz-plugin/tests/known_bugs/{1689_kept_field_loans,1732_stored_loan_kinds,1632_extend_field_loan}.rs \
  rustviz-plugin/tests/shapes/{cxrt1_p23_vec_splice,cxrt1_p21_scan_state,cxrt1_p25_btree_split_append}.rs \
  "$RUNDIR"/dirs/task/ref/combos/programs/fsm_two_phase_vec_push_enum.rs; do
    rustc --edition 2024 --crate-type lib --emit mir --out-dir "$M" -Awarnings \
      -Zdump-mir-dir="$M" -Zdump-mir=renumber -Zdump-mir-exclude-pass-number \
      -Zmir-include-spans=yes "$src"
    rustc --edition 2024 --crate-type lib -Awarnings -Zunpretty=hir-tree "$src" >"$M/${src##*/}.hir"
    echo "accepted ${src##*/}"
done
