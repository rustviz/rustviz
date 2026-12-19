"""A statement about both outcomes must withdraw both credits if broken."""
from svg_replays import run

narrow = ("on both paths", "on one path")
expanded = ("on both paths", "when the call returns")
action = (" ends", " starts")
mut = ("mutable borrow", "unique borrow")
direct = "one_line_arm_join_leg_1321"
later = "one_line_join_below_1392"
copy = "one_line_arm_ref_end_1277"
wrap = "rv3_issues/1695_mut_read_then_oneline_if"
run([
    (direct, 3, 11, 0, [narrow, action, ("for r2", "for r3"), "row", "role", "column", "lane", "hidden"]),
    (direct, 3, 20, 0, [expanded, mut, ("The mutable", "When c is true, the mutable"), "column", "row"]),
    (copy, 3, 10, 0, [narrow, action, ("of a", "of b"), "hidden", "row"]),
    (copy, 4, 56, 0, [expanded, mut, ("for rb", "for ra"), "lane", "column"]),
    (copy, 5, 11, 0, [narrow, ("for rd", "for rb"), "hidden", "role"]),
    ("edition2024/fork_edge_places_1884", 11, 16, 0, [narrow, ("of *s", "of s"), "row", "column", "lane"]),
    ("iflet_one_line_ref_binding", 3, 54, 0, [narrow, ("of opt", "of s"), "role", "hidden"]),
    ("match_on_borrow_binding_1235", 6, 19, 0, [narrow, mut, "row", "column"]),
    (later, 8, 23, 0, [expanded, ("of s", "of t"), "column", "row", "hidden"]),
    (later, 8, 33, 0, [narrow, ("of t", "of s"), "lane", "role"]),
    ("rv3_issues/1572_oneline_if_end_order_b", 3, 20, 0, [narrow, ("for m2", "for m1"), "role", "lane"]),
    (wrap, 3, 15, 0, [narrow, ("created for r", "created for push"), "row", "hidden"]),
    (wrap, 3, 29, 0, [expanded, ("for r ends", "for s ends"), "column", "lane"]),
    ("edition2024/progen_1906_2711_39_invalid_state", 3, 31, 0, [narrow, mut, "row", "hidden"]),
])
