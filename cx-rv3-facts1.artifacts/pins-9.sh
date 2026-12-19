set -eu
export PATH="$RUNDIR/$1/bin:$PATH"
which cargo-rv-plugin
cargo test --locked -p rustviz-lib --test tooltip_v2 -- both_split_results_stay_on_the_successful_iteration a_long_projected_receipt_keeps_its_time_and_referent a_long_condition_keeps_the_store_and_its_binding_line
