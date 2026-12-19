set -eu
export PATH="$R/$1/bin:$PATH"
which cargo-rv-plugin
cargo test -p rustviz-lib --locked --test tooltip_v2 -- a_while_let_failure_is_a_loop_exit a_later_move_does_not_hide_a_readable_sibling a_span_can_outlast_the_readable_sibling conditional_field_move_is_still_conditional immediate_receiver_between_shared_uses_has_its_own_exit nested_pair_of_reborrow_arguments_identifies_both_endings
