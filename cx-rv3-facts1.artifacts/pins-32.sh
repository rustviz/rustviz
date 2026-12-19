set -eu
export PATH="$RUNDIR/$1/bin:$PATH"
command -v cargo-rv-plugin
cargo test --locked -p rustviz-lib --test tooltip_v2 -- book_calls_ a_single_named_input_keeps_the_reference_and_its_recipient two_reborrows_of_one_rc_keep_the_correct_consumers_and_arguments source_dot_names_the_addition a_chained_receiver_only_names_the_input_that_went_to_parameter_one
