"""Mutate the actual paired call captions and their branch evidence."""
from svg_replays import run

a = "box_deref_call_lender_1505"
b = "element_box_field_borrow_1176"
c = "match_ref_binding_last_use"
d = "match_shared_ref_binding_last_use"
e = "or_pattern_ref_last_use"
f = "fork_write_ends_1884"
g = "rv3_part_loan_arms"
h = "p4_join_review"
i = "rv3_1916_drop_holder_short_circuit_release"
duration = ("until the call returns", "before the call", "until return", "before entry")
run([
    (a, 13, 178, 0, [duration, ("*b", "b"), ("push", "pop"), "hidden", "column"]),
    (a, 13, 0, 1, ["lane", "role"]),
    (b, 7, 156, 0, [("push", "clear"), ("b.name", "b.age"), "row", "hidden"]),
    (b, 7, 158, 1, ["role", "column"]),
    (c, 3, 57, 0, [duration, ("t.0", "t.1"), ("requires mut on t", "requires mut on x"), "row"]),
    (c, 3, 65, 1, [("push_str", "push"), "hidden"]),
    (d, 3, 64, 0, [("t.0", "o.0"), "role"]),
    (d, 3, 0, 1, [("push_str", "clear"), "row"]),
    (e, 3, 64, 0, [("t.1", "t.0"), "column"]),
    (e, 3, 71, 1, [("t.1", "t.0"), "lane", "hidden"]),
    (f, 6, 32, 0, [("first is true", "first is false"), "no-lane", "column"]),
    (f, 6, 35, 1, [("item.0", "item"), "role"]),
    (g, 8, 20, 0, [("ends", "starts"), ("left is true", "left is false"), ("p.a", "p.b"), "lane"]),
    (g, 8, 0, 1, [("clear", "push"), "hidden"]),
    (h, 9, 15, 0, [("c is true", "c is false"), ("push", "clear"), "role"]),
    (h, 18, 0, 0, [duration, ("d is true", "d is false"), "no-lane", "hidden"]),
    (h, 18, 21, 1, [("c is true and ", ""), "column"]),
    (i, 9, 39, 0, [("d is true", "d is false"), ("clear", "push"), "row"]),
    (i, 9, 42, 1, [("c is true", "c is false"), "role", "lane"]),
])
