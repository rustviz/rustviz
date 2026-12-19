#!/bin/bash
# Give the same language construct a HIR node, a raw span and MIR witnesses.
set -euo pipefail
export TMPDIR="$RUNDIR/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01
M="$RUNDIR/big/question-mir"
mkdir -p "$M"
rustc --version --verbose
sed -n '/^fn question_path_short_circuit_guard_keeps_both_tests()/,/^"#,$/{
    /^        r#"enum Score {/,/^"#,$/{ /^"#,$/d; s/^        r#"//;p; }
}' rustviz-lib/tests/tooltip_v2.rs >"$M/short_guard.rs"
grep -qx 'fn main() {}' "$M/short_guard.rs"
for src in cx-rv3-facts1.artifacts/question-extra/*.rs \
           rustviz-plugin/tests/edition2024/if_let_chain_else_write_through.rs \
           "$RUNDIR"/big/generated/seed97001_{000325,001858,002954}.rs \
           rustviz-plugin/tests/edition2024/progen_1906_2711_{42_oracle_borrowed,remaining_02}.rs \
           rustviz-plugin/tests/try_block_drops_1656.rs \
           rustviz-plugin/tests/{try_after_fnonce_call_1136,identity_closure}.rs \
           rustviz-plugin/tests/edition2024/rv3_1969_00108.rs \
           "$M/short_guard.rs" \
           "$RUNDIR"/dirs/task/ref/combos/programs/enum_guard_before_range_arm.rs \
           "$RUNDIR"/big/generated/seed97001_{000334,000543,002257,002575}.rs \
           rustviz-plugin/tests/known_bugs/{1660_try_after_diverging_assignment,1724_try_if_condition,1699_try_projected_place,1736_try_call_arguments}.rs \
           rustviz-plugin/tests/rv3_issues/{1660_try_after_returning_assign,1724_try_in_if_cond_assign_in_body}.rs \
           rustviz-plugin/tests/try_two_operands_on_a_line.rs \
           "$RUNDIR"/dirs/task/ref/combos/programs/{try_op_in_destr_assign_rhs_preserves_old_lhs_on_none,try_op_unwraps_option_box_moving_heap_ownership}.rs;do
    key=$(basename "$src" .rs)
    rustc --edition 2024 --crate-type lib --emit mir --out-dir "$M" -Awarnings \
      -Zdump-mir-dir="$M" "-Zdump-mir=renumber|ElaborateDrops" -Zdump-mir-exclude-pass-number \
      -Zmir-include-spans=yes "$src"
    rustc --edition 2024 --crate-type lib -Awarnings -Zunpretty=hir-tree "$src" >"$M/$key.hir"
    echo "accepted $src"
done
