"""Changing either participant, restoration or receipt invalidates the exchange."""
from svg_replays import run

cases = []
for f, o, n in [("borrow_end_nll", 10, 10), ("destructure_cycle_1343", 5, 140),
                ("ref_swap_keeps_borrow", 3, 221)]:
    cases.extend([
        (f, o, n, 0, [("m2", "wrong"), ("m1", "wrong"), "hidden", "column"]),
        (f, o, n+1, 1, [("until this assignment", "after this assignment"), "role", "lane"]),
        (f, o, n+7, 1, [("now points", "never points", "for m2", "for m1"), "row"]),
        (f, o, n+10, 0, [("reference moved from m1", "reference moved from m2"), "lane"]),
        (f, o, n+14, 1, [("a mutable reference", "an immutable reference"), "column", "hidden"]),
        (f, o, n+18, 0, [("last direct", "first direct", "Last direct", "First direct"), "role", "row"]),
    ])
run(cases)
