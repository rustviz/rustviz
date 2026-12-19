#!/bin/bash
set -euo pipefail
export TMPDIR=$RUNDIR/tmp RUSTUP_TOOLCHAIN=nightly-2026-05-01
base=$RUNDIR/big/order59-mir
mkdir -p "$base"
rustc -Vv
for file in rustviz-plugin/tests/{known_bugs/1621_two_phase_reborrow,nrfix2_twophase_repoint,fubatch4_cond_assign_ref_loop_slant,edition2024/chain_assigns_mut_ref_603,edition2024/chain_assigns_call_ref_1068,struct_literal_moves_1143}.rs scripts/attachment-tests/proof_inputs.rs "$RUNDIR/dirs/task/ref/combos/programs/generic_array_slice_pat_copy_vs_move.rs";do
    rustc --crate-type lib --edition 2024 --emit mir -Awarnings --out-dir "$base" \
        -Zdump-mir-dir="$base" '-Zdump-mir=renumber|nll' -Zdump-mir-exclude-pass-number \
        -Zmir-include-spans=yes "$file"
    echo "accepted $file"
done
tar -C "$base" -czf cx-rv3-facts1.artifacts/cp59-mir.tar.gz --exclude="*.dot" .
