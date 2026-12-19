"""Reborrow reassignments at a loop, a guard and a chained condition."""
from svg_replays import run

tree = "vfix2_tree_insert_cursor"
segments = "p4_reference_segments"
none = ("matches Some", "matches None")
after = ("On each pass", "After the loop")
kind = ("a mutable reference", "an immutable reference")
run([
    ("cursor_as_mut_main_2023", 6, 50, 0, [after, "no-lane", "hidden"]),
    ("combos/list_cursor_mut_reborrow_loop", 12, 25, 0, [kind, "lane", "row"]),
    (tree, 7, 24, 0, [("node.val", "other.val"), "no-lane"]),
    (tree, 7, 35, 0, [("is false", "is true"), "column"]),
    (segments, 15, 12, 0, [("flag is true", "flag is false"), "row", "hidden"]),
    (segments, 16, 23, 0, [("In the else branch", "In the then arm"), "lane"]),
    ("match_guard_assigns_ref_603", 3, 61, 0, [none, "role", "no-lane"]),
    ("edition2024/chain_assigns_ref_603", 3, 24, 0, [none, "hidden"]),
    ("edition2024/chain_assigns_call_ref_1068", 6, 44, 0, ["no-lane", "hidden"]),
    ("edition2024/fubatch2_chain_copies_ref_1068", 3, 25, 0, ["no-lane", ("through q", "through r")]),
    ("edition2024/chain_assigns_mut_ref_603", 3, 16, 0, [kind, "no-lane"]),
    ("edition2024/fubatch2_chain_moves_mut_ref_1068", 3, 17, 1, [("*q", "*s"), "hidden"]),
    ("fubatch2_guard_copies_ref_1068", 3, 39, 0, [("through q", "through r"), "source"]),
    ("fubatch4_cond_assign_ref_loop_slant", 3, 61, 0, [("pass where n", "pass where r"), "no-lane"]),
    ("p4_iterator_review", 22, 43, 0, [after, "lane", "row"]),
])
