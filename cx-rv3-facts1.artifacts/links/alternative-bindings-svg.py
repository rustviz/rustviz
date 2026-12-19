"""Swap an alternative, a sibling, a variant or the path of a field."""
from svg_replays import run

a = "or_pattern_arms"
b = "rv3_closure_review"
c = "or_pattern_join_review"
run([
    (a, 3, 219, 0, [("Err part", "Ok part"), ("second pattern", "first pattern"), "hidden"]),
    (a, 3, 225, 1, [("Ok part", "Err part"), "column", "no-lane", "role"]),
    (b, 7, 54, 0, [("candidate", "result"), "lane", "row"]),
    (b, 7, 46, 1, [("second pattern", "third pattern"), "column", "hidden"]),
    (c, 3, 2, 0, [("third pattern", "second pattern"), ("t.2", "t.1"), "column", "lane"]),
    (c, 3, 3, 1, [("for x", "for y", "supplies x", "supplies y"), "row", "hidden"]),
    (c, 3, 9, 1, [("second pattern", "third pattern"), "column", "role"]),
    (c, 4, 26, 0, [("from t.2.0", "from t.2.1"), "role", "hidden"]),
    ("or_pattern_let_different_places_copy", 3, 9, 0, [("t.0", "t.1"), "row", "lane"]),
    ("or_pattern_struct_different_places", 8, 140, 0, [("c.1", "c.0"), "column", "row"]),
    ("rv3_issues/1804_or_pattern_sibling_bindings", 3, 6, 0,
     [("x receives", "y receives", "in x.", "in y."), "hidden", "role"]),
])
