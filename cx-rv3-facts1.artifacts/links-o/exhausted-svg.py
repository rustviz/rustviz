"""A particular empty claim must disappear if either half changes."""
from svg_replays import run

run([
    ("branch_value_local_994", 4, 15, 0, [("Nothing", "Everything"), "row", "hidden", "lane", "column"]),
    ("edition2024/dead_else_987", 6, 77, 0, [("Nothing", "Something"), "row", "role"]),
    ("edition2024/if_let_chain_irrefutable_move", 3, 95, 0, [("pair", "other"), "hidden", "lane", "role"]),
    ("known_bugs/1711_struct_inner_move_chain", 10, 80, 0, [("Nothing", "Something"), "column", "lane"]),
    ("call_arg_branch_value_1174", 6, 142, 0, [("String", "Vec"), "row", "column", "role", "lane"]),
    ("match_guard_reads_binding", 3, 123, 0, [("String", "Other"), "hidden", "role"]),
    ("struct_literal_moves_1173", 12, 426, 0, [("Nothing", "Everything"), "hidden", "role", "lane"]),
    ("combos/enum_guard_before_range_arm", 10, 70, 0, [("score", "other"), "row", "role", "column"]),
    ("combos/fsm_cond_init_from_enum_match", 11, 37, 0, [("Banned", "Other"), ("L13", "L15"), "column", "hidden"]),
    ("known_bugs/1594_let_else_one_line_binds_at_join", 8, 101, 0, [("None", "Some"), "row", "role", "lane"]),
    ("known_bugs/1585_unused_ref_binding_nested_return", 6, 24, 0, [
        ("Some", "None"), ("is true", "is false"), ("L16", "L18"), "hidden", "lane"]),
    ("edition2024/if_let_chain_else_try_moved", 4, 158, 0, [
        ("? fails", "? succeeds"), ("String", "Other"), ("L12", "L13"), "row", "role", "column"]),
])
