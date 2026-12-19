"""Edit the exact field in a test and the pointer-reachable scalar caption."""
from svg_replays import run

a = "aggregate_hold_end_1941"
b = "box_payload_whole_move_898"
run([
    (a, 20, 3, 0, [("value.0", "value.1"), "row", "hidden"]),
    (a, 20, 4, 0, [("value.0", "value.1"), "column", "lane"]),
    (a, 20, 3, 0, [("value.1", "value.0"), "column", "role"]),
    (b, 4, 6, 0, [("b1.1", "b1.0"), "row", "role"]),
    (b, 4, 105, 0, [("copies", "moves"), "hidden", "lane"]),
    ("known_bugs/1653_or_pattern_unreachable", 6, 7, 0, [("if_pair.2", "if_pair.0"), "column", "row"]),
    ("or_pattern_different_places_copy", 3, 1, 0, [("t.1", "t.0"), "lane", "hidden"]),
    ("or_pattern_let_different_places_copy", 3, 5, 0, [("copies", "moves"), "row", "role"]),
    ("ref_pattern_whole_880", 3, 1, 0, [("*r", "r"), "hidden", "lane"]),
    ("combos/or_pat_inside_at_binding_copy_vs_ref", 3, 1, 0, [("pair.0", "pair.1"), "column", "role"]),
])
