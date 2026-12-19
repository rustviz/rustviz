"""Edit the declared end, origin and arm in each style on the final panels."""
from svg_replays import run

run([
    ("block_break_local_1288", 7, 11, 0, [("g.name", "g.bio"), "role", "source", "destination"]),
    ("block_break_local_1288", 7, 11, 1, [("L25", "L24"), ("true", "false"), "column", "row"]),
    ("block_break_local_1288", 8, 11, 1, [("t.0", "t.1"), ("L33", "L34"), "hidden"]),
    ("branch_local_ref_value_1453", 3, 23, 0, [("copy", "move"), "source", "role"]),
    ("branch_local_ref_value_1453", 3, 23, 1, [("immutable", "mutable"), ("L19", "L18"), "lane", "row"]),
    ("break_field_out_1280", 16, 11, 1, [("0 arm", "1 arm"), "role", "column"]),
    ("combos/continue_inside_guarded_match_arm_in_loop", 3, 30, 0, [("false", "true"), "source", "destination"]),
    ("combos/continue_inside_guarded_match_arm_in_loop", 3, 30, 1, [("L9", "L8"), "column", "hidden"]),
    ("combos/labeled_block_break_value_shadows_outer_name", 8, 6, 1, [("L15", "L5"), "role", "lane"]),
    ("crfix2_guard_payload_len", 3, 9, 1, [("Some", "None"), "lane", "row"]),
    ("crfix2_guard_payload_len", 3, 35, 0, [("Some", "None"), "hidden", "role"]),
    ("crfix3_guard_arm_label", 3, 42, 1, [("L9", "L10"), "lane", "hidden"]),
    ("issue_1909_skipped_tail", 3, 8, 1, [("false", "true"), ("tp.0", "tp.1"), "role"]),
    ("nrfix2_operator_calls", 6, 43, 1, [("L29", "L26"), "lane", "column"]),
    ("rtfix1_rt05_match_at_ref_and_guard", 6, 15, 0, [("moved.value", "moved.key"), "destination", "row"]),
    ("branch_local_ref_value_1453", 3, 23, 2, [("current reference", "other reference"), "column", "role"]),
    ("crfix2_guard_payload_len", 3, 9, 2, [("moved to r", "moved to u"), "role", "hidden"]),
    ("crfix3_guard_arm_label", 3, 42, 2, [("moved to r", "moved to u"), "row", "column"]),
    ("combos/continue_inside_guarded_match_arm_in_loop", 3, 30, 2, [("moved to s", "moved to u"), "role"]),
])
