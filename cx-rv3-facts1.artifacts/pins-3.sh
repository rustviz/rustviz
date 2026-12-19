set -eu
export PATH="$R/$1/bin:$PATH"
which cargo-rv-plugin
cargo test -p rustviz-lib --locked --test tooltip_v2 -- simultaneous_pattern_moves_keep_both_fields nested_and_direct_siblings_have_distinct_readable_intervals the_payload_move_is_certain_only_before_merging a_local_retires_at_the_return_that_ends_its_path a_failed_question_retires_the_binding_on_the_question_row
