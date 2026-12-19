#!/bin/bash
set -euo pipefail
export TMPDIR="$RUNDIR/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01
b="$RUNDIR/big"
out="$b/phase63-trigger-mir"
mkdir -p "$out"
rustc -Vv >"$out/toolchain"
for f in rustviz-plugin/tests/{closure_field_capture_through_ref_1093,rv3_part_loan_arms,edition2024/progen_1906_1127_45_sibling_holder,struct_update_after_return_1530,rv3_issues/1692_for_collect_two_fields_self}.rs "$b/generated"/seed97001_{000023,000158,000262,001853,002026,002518,002687,003031}.rs;do
    rustc --crate-type lib --edition 2024 --emit mir -Awarnings --out-dir "$out" \
        -Zdump-mir-dir="$out" '-Zdump-mir=renumber|nll' -Zdump-mir-exclude-pass-number \
        -Zmir-include-spans=yes "$f"
done
tar -C "$out" -czf "$b/phase63-trigger-mir.tar.gz" --exclude='*.dot' .
