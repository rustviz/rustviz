"""Challenge the selected field, holder, path and conditional release in the real SVG."""
from svg_replays import run

branch = "or_pattern_if_let_ref_different_places"
arm = "combos/or_pat_ref_mut_consistent_binding_mode"
select = ("None then Some", "Some then None")
other = ("matches Some", "matches None")
borrow = ("receives an immutable reference to", "returns", "borrowed for", "given by")
receive = ("now holds", "lost", "gets", "lost")
field = ("t.1", "t.0")
possible = ("possible ", "certain ")
end = ("stops tracking", "continues to track", "ends.", "continues.")
run([
    (branch, 3, 17, 0, [select, borrow, field, "source", "destination", "role", "lane", "hidden", "row"]),
    (branch, 3, 19, 1, [other, receive, "column", "role", "row"]),
    (branch, 3, 61, 0, [end, possible, field, ("created for x", "created for r"), "lane", "no-lane", "row", "column"]),
    (arm, 3, 11, 0, [("Some then None", "None then Some"), ("pair.0", "pair.1"), ("mutable", "immutable"), "row"]),
    (arm, 3, 9, 1, [receive, select, "column", "row"]),
    (arm, 3, 20, 0, [possible, ("pair.0", "pair.1"), ("mutable", "immutable"), "role", "row", "hidden"]),
    ("or_pattern_if_let_guard_ref_different_places", 3, 31, 0, [("matching None", "matching Some"), field, "lane"]),
    ("or_pattern_let_else_ref_different_places", 3, 66, 0, [possible, end, "role", "lane"]),
    ("or_pattern_while_let_ref_different_places", 3, 64, 0, [end, possible, "lane", "row"]),
])
