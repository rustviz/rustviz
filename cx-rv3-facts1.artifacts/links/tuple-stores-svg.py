"""Mutate either position of a complete temporary tuple in the actual panel."""
from svg_replays import run

swap = "destructure_cycle_1343"
pattern = "match_tuple_literal_moves"
cycle = "edition2024/assignment_replacements_p4"
calls = "combos/destr_assign_into_moved_struct_fields"
run([
    (pattern, 3, 12, 0, [("first field", "second field"), "source", "destination"]),
    (pattern, 3, 12, 2, [("second field", "first field"), "source", "row"]),
    (pattern, 3, 12, 3, [("y’s resource", "x’s resource", "y moved", "x moved"), "column"]),
    ("or_pattern_tuple_scrutinee", 4, 12, 4, [("third field", "first field"), "hidden"]),
    ("iflet_tuple_pattern", 3, 106, 0, [("temporary tuple", "temporary array"), "lane"]),
    ("tuple_scrutinee_ref_1363", 6, 13, 2, [("from q", "from p"), "role"]),
    ("tuple_scrutinee_exit_drops", 5, 7, 2, [("Move from", "Copy from"), "hidden"]),
    ("edition2024/tuple_let_chain_971", 7, 6, 0, [("from o", "from u"), "destination"]),
    ("shapes/v13b_f07min_m4", 3, 6, 1, ["hidden", "lane", "column"]),
    (swap, 5, 8, 1, [("moves b into", "moves a into", "b moves", "a moves"), "lane"]),
    (swap, 5, 8, 2, [("moved from b", "moved from a"), "hidden", "source"]),
    (swap, 5, 46, 4, [("a temporary", "a different place"), "row"]),
    (swap, 5, 46, 8, [("moved from a", "moved from b"), "role"]),
    ("destructure_assign_parts", 8, 91, 2, [("moved from q", "moved from p"), "column"]),
    (cycle, 13, 24, 7, [("incoming", "other"), "source"]),
    (calls, 6, 5, 0, [("result of String::from", "result of make"), "column"]),
    (calls, 6, 5, 3, [("p.b", "p.a"), "hidden"]),
    ("combos/arm_move_then_destr_assign_restores_both", 3, 15, 4, [("String::from", "make"), "row"]),
    ("combos/generic_mem_swap_vs_destr_assign_swap", 4, 6, 0, ["hidden", "lane"]),
])
