set -eu
export PATH="$RUNDIR/$1/bin:$PATH"
which cargo-rv-plugin
cargo test --locked -p rustviz-lib --test tooltip_v2 -- argument_fields_belong_to_values all_scrutinee_variants slice_pattern_condition_before_a_written_comparison
