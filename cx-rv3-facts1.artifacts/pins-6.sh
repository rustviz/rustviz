set -eu
export PATH="$RUNDIR/$1/bin:$PATH"
which cargo-rv-plugin
cargo test --locked -p rustviz-lib --test tooltip_v2 -- a_chained_receiver_only_names_the_input_that_went_to_parameter_one both_outcomes_of_a_let_else_account_for_the_drop_of_the_input both_scope_exits_prove_the_same_empty_product a_receipt_inside_a_destructuring_let_waits_for_the_binding
