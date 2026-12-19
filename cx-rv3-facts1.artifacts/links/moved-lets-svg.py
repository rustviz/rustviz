"""Swapped slots, qualifier, source state and permission to assign again."""
from svg_replays import run

run([
    ("assigned_again_value_841", 5, 5, 2, [("until you assign it a new value", "for now",
                                           "until reassigned", "for now"), "role", "column"]),
    ("assigned_again_value_841", 5, 5, 0, [("m to n", "n to m"), "destination"]),
    ("borrow_end_nll", 8, 7, 1, [("mutable reference", "immutable reference"), "row"]),
    ("borrow_end_nll", 6, 17, 2, [("H value", "K value"), "hidden"]),
    ("box_reboxed_after_deref_move_1145", 6, 18, 2, [("Box value", "Vec value"), "lane"]),
    ("combos/ed2024_closure_moves_one_field_outer_reinits_it", 6, 18, 2,
     [("Pair value", "Triple value"), "row"]),
    ("p4_array_branch", 3, 3, 2, [("This array", "This tuple"), "hidden"]),
    ("aggregate_hold_end_1941", 26, 23, 2, [("This tuple", "This array"), "column"]),
    ("closure_capture_arm_tail_1523", 3, 10, 1, [("When flag is true", "In the else branch"), ("L11", "L10")]),
    ("closure_capture_arm_tail_1523", 3, 11, 0, [("When flag is true", "In the else branch"), "source"]),
    ("closure_capture_arm_tail_1523", 3, 14, 2, [("In the else branch", "When flag is true"), "lane"]),
    ("shadow_rebind_chain", 3, 9, 0, [("s₂", "s"), "source", "hidden"]),
])
