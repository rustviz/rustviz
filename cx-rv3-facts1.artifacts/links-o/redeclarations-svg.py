"""Mutate one actual closing dot while retaining the same spelling on its column."""
from svg_replays import run

skip = ("scope", "loop")
start = ("Start", "Middle")
guard = ("x &amp;gt; 5", "x &amp;gt; 7")
wrong = ("Some", "None")
run([
    ("combos/fsm_loop_consume_and_reinit_state", 13, 51, 0, [skip, start, "column", "role", "hidden", "lane", "row"]),
    ("combos/nested_match_guard_before_range_inner", 3, 134, 0, [skip, ("tag ", "other "), "column", "row"]),
    ("edition2024/if_let_chain_reused_name", 3, 107, 0, [skip, ("false", "true"), wrong, "role", "row"]),
    ("edition2024/whole_value_moved_by_chain_953", 4, 196, 0, [skip, guard, "column", "row"]),
    ("identity_by_mir_local", 9, 73, 0, [("result ", "slot "), "row", "column"]),
    ("identity_static_columns", 3, 36, 0, [skip, "column", "lane"]),
    ("nfix1_mixed_mut_header", 3, 21, 0, [("label₂", "label"), wrong, "row"]),
    ("or_pattern_let_shadowed_name", 3, 99, 0, [("x₂", "x₁"), "role", "row"]),
    ("p4_box_join", 3, 29, 0, [skip, "column", "hidden"]),
    ("pattern_binding_identity", 3, 15, 0, [skip, "column", "row"]),
    ("shapes/v13b_f03_option_mut_juggle", 3, 38, 0, [skip, wrong, "lane", "row"]),
    ("shared_column_scope_end", 6, 57, 0, [skip, ("On each pass", "After the loop"), "hidden", "row"]),
])
