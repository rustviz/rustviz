"""Damage the guarded arm and the next arm independently in the viewer."""
from svg_replays import run

run([
    ("crfix2_guard_payload_len", 3, 28, 2, [("false", "true"), ("String in o", "other"), "lane", "row", "hidden"]),
    ("match_guard_reads_binding", 3, 38, 0, [("guard", "arm"), "lane", "column", "role"]),
    ("known_bugs/1595_struct_arm_parts_moved", 26, 9, 2, [("y.a", "y.b"), "column", "lane", "hidden"]),
    ("partial_move_one_arm_tuple", 3, 26, 2, [("t.1.0", "t.1.1"), "hidden", "lane", "role"]),
    ("partial_move_one_arm_tuple", 3, 14, 0, [("guard", "arm"), "hidden", "column", "row"]),
    ("match_tuple_literal_moves", 3, 128, 1, [("t.1.1", "t.1.0"), "lane", "row", "role"]),
    ("slice_elem_moves_1285", 6, 34, 2, [("arr[0]", "arr[1]"), "hidden", "row", "lane"]),
    ("slice_elem_moves_1285", 6, 36, 1, [("guard", "arm"), "column", "row", "role"]),
    ("slice_patterns_all_elems_1302", 8, 23, 0, [("am[0]", "am[1]"), "lane", "column", "role"]),
    ("combos/guard_with_rest_pat_partial_move", 7, 14, 2, [("false", "true"), "column", "row", "hidden"]),
])
