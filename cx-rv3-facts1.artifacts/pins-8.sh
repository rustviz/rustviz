set -eu
export PATH="$RUNDIR/$1/bin:$PATH"
which cargo-rv-plugin
cargo test --locked -p rustviz-lib --test tooltip_v2 -- arm_lines_draw_the_state_before_merging one_pattern_has_one_sentence_on_both_dots a_remaining_field_prevents_a_pair_claim an_incoming_lane_keeps_its_value_before_the_shared_merge simultaneous_pattern_moves_keep_both_fields
